//! Document-start Content Shield & YouTube First-Party Ad Pruner.
//! Injected via `WebViewBuilder::with_initialization_script` (`AddScriptToExecuteOnDocumentCreated`)
//! so hooks execute BEFORE any page script runs.

/// Build the complete initialization script for a content tab, combining:
/// 1. Authenticated Nuvora IPC bridge (shortcuts, zoom, mouse back/forward, cosmetic DOM scanner)
/// 2. Universal cosmetic ad-container shield + anti-popunder guard
/// 3. YouTube first-party JSON payload ad-pruner (`ytInitialPlayerResponse`, `ytInitialData`,
///    `/youtubei/v1/player`, `/browse`, `/next`, `/search`) + instant `.ad-showing` skipper.
pub fn build_tab_init_script(tab_id: u32, ipc_secret: &str, shields_enabled: bool) -> String {
    let enabled_lit = if shields_enabled { "true" } else { "false" };
    format!(
        r#"(()=>{{
const TOK="{ipc_secret}:";
const TAB_ID={tab_id};
window.__nvShieldsOn={enabled_lit};

const raw=window.ipc&&window.ipc.postMessage?window.ipc.postMessage.bind(window.ipc):null;
if(raw){{
  try{{delete window.ipc;}}catch(_){{}}
}}
const send=m=>{{if(raw)raw(TOK+m);}};

// --- 1. Browser Chrome Input & Shortcut Bridge (top & subframes) ---
window.addEventListener('mousedown',()=>send('menu:close'),true);
window.addEventListener('mouseup',e=>{{
  if(e.button===3){{e.preventDefault();send('back');}}
  else if(e.button===4){{e.preventDefault();send('fwd');}}
}},true);
let wAcc=0,wTs=0,zoomWheel=null;
window.addEventListener('wheel',e=>{{
  if(!e.ctrlKey)return;
  const now=performance.now();
  if(now-wTs>250)wAcc=0;
  wTs=now;
  wAcc+=e.deltaY;
  if(Math.abs(wAcc)>=35){{
    send(wAcc<0?'zoom:in':'zoom:out');
    wAcc=0;
  }}
}},{{passive:true,capture:true}});
// Non-passive wheel listener would force every scroll through the busy main thread.
// Only install it while Ctrl is held, to keep native Ctrl+wheel zoom from scrolling.
window.addEventListener('keydown',e=>{{
  if(e.key==='Control'&&!zoomWheel){{
    zoomWheel=ev=>{{if(ev.ctrlKey)ev.preventDefault();}};
    window.addEventListener('wheel',zoomWheel,{{passive:false,capture:true}});
  }}
}},true);
window.addEventListener('keyup',e=>{{
  if(e.key==='Control'&&zoomWheel){{
    window.removeEventListener('wheel',zoomWheel,true);
    zoomWheel=null;
  }}
}},true);
window.addEventListener('keydown',e=>{{
  const k=(e.key||'').toLowerCase();
  const c=e.code||'';
  if(e.key==='F5'){{e.preventDefault();send('reload');return;}}
  if(e.key==='F6'){{e.preventDefault();send('focus_url');return;}}
  if(e.key==='F11'){{e.preventDefault();send('fullscreen');return;}}
  if(e.key==='F12'){{e.preventDefault();send('devtools');return;}}
  if(e.altKey&&!e.ctrlKey&&!e.metaKey){{
    if(k==='d'){{e.preventDefault();send('focus_url');}}
    else if(e.key==='ArrowLeft'){{e.preventDefault();send('back');}}
    else if(e.key==='ArrowRight'){{e.preventDefault();send('fwd');}}
    else if(e.key==='Home'){{e.preventDefault();send('home');}}
    return;
  }}
  if(!e.ctrlKey||e.altKey)return;
  if(e.key==='Tab'||e.key==='PageDown'||e.key==='PageUp'){{
    e.preventDefault();
    send((e.shiftKey||e.key==='PageUp')?'tab:prev':'tab:next');
    return;
  }}
  let cmd=null;
  if(e.key==='F4')cmd='key_close';
  else if(e.key==='Delete'&&e.shiftKey)cmd='clear:data';
  else if((k==='i'||k==='j'||k==='c')&&e.shiftKey)cmd='devtools';
  else if(k==='t'&&e.shiftKey)cmd='reopen';
  else if(k==='t')cmd='new';
  else if(k==='n'&&e.shiftKey)cmd='newp';
  else if(k==='n')cmd='newwin';
  else if(k==='w')cmd='key_close';
  else if(k==='l')cmd='focus_url';
  else if(k==='r')cmd='reload';
  else if(k==='h')cmd='open:history';
  else if(k==='j')cmd='downloads';
  else if(k==='p')cmd='print';
  else if(k==='b'&&e.shiftKey)cmd='bmbar:toggle';
  else if(k==='b'||(k==='o'&&e.shiftKey))cmd='open:bookmarks';
  else if(k==='d')cmd='bookmark:toggle';
  else if(k===',')cmd='open:settings';
  else if(k==='='||k==='+'||c==='Equal'||c==='NumpadAdd')cmd='zoom:in';
  else if(k==='-'||k==='_'||c==='Minus'||c==='NumpadSubtract')cmd='zoom:out';
  else if(k==='0'||c==='Digit0'||c==='Numpad0')cmd='zoom:reset';
  else if(k>='1'&&k<='9')cmd='tab:idx:'+k;
  if(cmd){{e.preventDefault();e.stopPropagation();send(cmd);}}
}},true);

// Do not run ad-blocking content shields on internal Nuvora surfaces
const host=(location.hostname||'').toLowerCase();
const proto=location.protocol||'';
if(host==='brows.internal'||proto==='brows:'||proto==='about:'||proto==='data:')return;

// --- 2. Style Injection Helper (works even at document_start before <head>) ---
const upsertStyle=(id,css)=>{{
  if(!window.__nvShieldsOn||!css)return;
  let el=document.getElementById(id);
  if(!el){{
    el=document.createElement('style');
    el.id=id;
    (document.head||document.documentElement)?.appendChild(el);
  }}
  if(el.textContent!==css)el.textContent=css;
}};

const removeShieldStyles=()=>{{
  for(const id of ['nv-base-cosmetic','nv-yt-shield','nv-cosmetic','nv-dom-cosmetic']){{
    document.getElementById(id)?.remove();
  }}
}};

const BASE_AD_CSS=`
ins.adsbygoogle,.adsbygoogle,[id^="google_ads_iframe"],[id^="div-gpt-ad"],
iframe[src*="doubleclick.net"],iframe[src*="googlesyndication.com"],
iframe[src*="googleadservices.com"],iframe[src*="adsterra"],
iframe[src*="highperformanceformat.com"],iframe[src*="effectivegatecpm.com"],
iframe[src*="exosrv.com"],iframe[src*="exoclick.com"],iframe[src*="popads.net"],
iframe[src*="propellerads"],iframe[src*="mgid.com"],iframe[src*="adskeeper"],
[data-ad-client],[data-google-query-id],.taboola-widget,[id^="taboola-"],
.OUTBRAIN,[data-widget-id^="outbrain"],.mgbox,[id*="ScriptRootC"]{{display:none!important}}
`;

const YT_AD_CSS=`
ytd-ad-slot-renderer,ytd-in-feed-ad-layout-renderer,ytd-display-ad-renderer,
ytd-statement-banner-renderer,ytd-banner-promo-renderer,ytd-banner-promo-renderer-background,
ytd-video-masthead-ad-v3-renderer,ytd-video-masthead-ad-primary-video-renderer,
ytd-video-masthead-ad-advertiser-info-renderer,ytd-primetime-promo-renderer,
#masthead-ad,#player-ads,ytd-player-legacy-desktop-watch-ads-renderer,
ytd-companion-slot-renderer,ytd-action-companion-ad-renderer,ytd-image-companion-ad-renderer,
ytd-promoted-sparkles-web-renderer,ytd-promoted-sparkles-text-search-renderer,
ytd-promoted-video-renderer,ytd-compact-promoted-video-renderer,ytd-search-pyv-renderer,
ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"],
ytd-merch-shelf-renderer,#merch-shelf,
ytd-rich-item-renderer:has(ytd-ad-slot-renderer),
ytd-rich-item-renderer:has(ytd-in-feed-ad-layout-renderer),
ytd-rich-item-renderer:has(ytd-display-ad-renderer),
ytd-rich-section-renderer:has(ytd-statement-banner-renderer),
ytd-rich-section-renderer:has(ytd-ad-slot-renderer),
ytd-item-section-renderer:has(> #contents > ytd-ad-slot-renderer),
ytd-reel-video-renderer:has(ytd-ad-slot-renderer),
ytm-promoted-sparkles-web-renderer,ytm-promoted-video-renderer,
ytm-companion-ad-renderer,ytm-ad-slot-renderer,
ytm-rich-item-renderer:has(ytm-ad-slot-renderer),
.ytp-ad-overlay-container,.ytp-ad-overlay-slot,.ytp-ad-image-overlay,.ytp-ad-text-overlay,
.ytp-ad-action-interstitial,.ytp-ad-action-interstitial-slot,
.ytp-ad-player-overlay-flyout-cta,.ytp-ad-message-container,.ytp-featured-product,
#movie_player.ad-showing .ytp-ad-player-overlay,
#movie_player.ad-showing .ytp-ad-player-overlay-layout,
#movie_player.ad-interrupting .ytp-ad-player-overlay,
#movie_player.ad-interrupting .ytp-ad-player-overlay-layout{{display:none!important}}
#movie_player.ad-showing video.html5-main-video,
#movie_player.ad-interrupting video.html5-main-video{{opacity:0!important}}
`;

const isYt=host==='youtube.com'||host.endsWith('.youtube.com')||host==='youtube-nocookie.com'||host.endsWith('.youtube-nocookie.com');

const ensureBaseStyles=()=>{{
  if(!window.__nvShieldsOn)return;
  upsertStyle('nv-base-cosmetic',BASE_AD_CSS);
  if(isYt)upsertStyle('nv-yt-shield',YT_AD_CSS);
}};

window.__nvSetShields=(on)=>{{
  window.__nvShieldsOn=!!on;
  if(!on)removeShieldStyles();
  else ensureBaseStyles();
}};

if(document.documentElement)ensureBaseStyles();
else document.addEventListener('readystatechange',ensureBaseStyles,{{once:true}});
window.addEventListener('DOMContentLoaded',ensureBaseStyles);

// --- 3. Anti-Popunder & Malicious window.open Guard ---
const POPUP_AD_RE=/(?:^|[./])(doubleclick\.net|googlesyndication\.com|googleadservices\.com|popads\.net|popadscdn\.net|popcash\.net|propellerads\.com|propu\.sh|monetag\.com|onclkds\.com|onclickalgo\.com|adsterra\.com|highperformanceformat\.com|effectivegatecpm\.com|profitablecpmrate\.com|profitablegatetocontent\.com|topcreativeformat\.com|alwingulla\.com|exoclick\.com|exosrv\.com|realsrv\.com|magsrv\.com|trafficstars\.com|tsyndicate\.com|clickadu\.com|clksite\.com|hilltopads\.net|ad-maven\.com|admaven\.com|galaksion\.com|evadav\.com|adcash\.com|juicyads\.com|trafficjunky\.net)(?:[/:?#]|$)/i;
const origOpen=window.open;
if(typeof origOpen==='function'){{
  const guardedOpen=function(url,...rest){{
    if(window.__nvShieldsOn&&typeof url==='string'&&POPUP_AD_RE.test(url)){{
      send('shield:blocked');
      return null;
    }}
    return Reflect.apply(origOpen,this,[url,...rest]);
  }};
  try{{
    Object.defineProperty(guardedOpen,'toString',{{value:()=>origOpen.toString()}});
    window.open=guardedOpen;
  }}catch(_){{}}
}}

// --- 4. YouTube First-Party Ad Pruner & Instant Video Ad Skipper ---
if(isYt){{
  const AD_KEYS=['adPlacements','playerAds','adSlots','adBreakHeartbeatParams'];
  const AD_RENDERER_KEYS=[
    'adSlotRenderer','inFeedAdLayoutRenderer','displayAdRenderer',
    'promotedSparklesWebRenderer','promotedSparklesTextSearchRenderer',
    'promotedVideoRenderer','compactPromotedVideoRenderer','searchPyvRenderer',
    'statementBannerRenderer','videoMastheadAdV3Renderer','primetimePromoRenderer',
    'playerLegacyDesktopWatchAdsRenderer','companionAdRenderer','actionCompanionAdRenderer'
  ];

  const isAdEntry=(item)=>{{
    if(!item||typeof item!=='object')return false;
    for(const k of AD_RENDERER_KEYS){{
      if(k in item)return true;
    }}
    const ri=item.richItemRenderer&&item.richItemRenderer.content;
    if(ri&&typeof ri==='object'){{
      for(const k of AD_RENDERER_KEYS){{
        if(k in ri)return true;
      }}
    }}
    const rs=item.richSectionRenderer&&item.richSectionRenderer.content;
    if(rs&&typeof rs==='object'){{
      for(const k of AD_RENDERER_KEYS){{
        if(k in rs)return true;
      }}
    }}
    return false;
  }};

  const pruneNode=(node,depth,seen)=>{{
    if(!node||typeof node!=='object'||depth>11)return;
    if(seen.has(node))return;
    seen.add(node);

    if(Array.isArray(node)){{
      for(let i=node.length-1;i>=0;i--){{
        if(isAdEntry(node[i])){{
          node.splice(i,1);
        }}else if(node[i]&&typeof node[i]==='object'){{
          pruneNode(node[i],depth+1,seen);
        }}
      }}
      return;
    }}

    for(const k of AD_KEYS){{
      if(k in node){{
        delete node[k];
      }}
    }}

    if(node.playerResponse&&typeof node.playerResponse==='object'){{
      pruneNode(node.playerResponse,depth+1,seen);
    }}

    // Traverse known YouTube data containers without scanning unrelated huge blobs
    for(const key of [
      'contents','results','items','secondaryResults','twoColumnBrowseResultsRenderer',
      'twoColumnWatchNextResults','twoColumnSearchResultsRenderer','tabs','tabRenderer',
      'content','richGridRenderer','sectionListRenderer','itemSectionRenderer',
      'onResponseReceivedActions','onResponseReceivedEndpoints','appendContinuationItemsAction',
      'reloadContinuationItemsCommand','continuationItems','entries'
    ]){{
      const child=node[key];
      if(child&&typeof child==='object')pruneNode(child,depth+1,seen);
    }}
  }};

  const maybePruneYt=(obj)=>{{
    if(!window.__nvShieldsOn||!obj||typeof obj!=='object')return obj;
    if(
      'adPlacements' in obj||'adSlots' in obj||'playerAds' in obj||
      'adBreakHeartbeatParams' in obj||'playerResponse' in obj||
      'responseContext' in obj||'streamingData' in obj||'contents' in obj||
      'onResponseReceivedActions' in obj||'onResponseReceivedEndpoints' in obj
    ){{
      try{{pruneNode(obj,0,new WeakSet());}}catch(_){{}}
    }}
    return obj;
  }};

  // 4a. Hook window.ytInitialPlayerResponse & window.ytInitialData before YouTube defines them
  for(const prop of ['ytInitialPlayerResponse','ytInitialData']){{
    let val=window[prop];
    if(val&&typeof val==='object')maybePruneYt(val);
    try{{
      Object.defineProperty(window,prop,{{
        configurable:true,
        enumerable:true,
        get(){{return val;}},
        set(v){{
          val=maybePruneYt(v);
        }}
      }});
    }}catch(_){{}}
  }}

  // 4b. Hook JSON.parse transparently (preserving native toString)
  const origParse=JSON.parse;
  const wrappedParse=function(text,reviver){{
    const res=Reflect.apply(origParse,this,[text,reviver]);
    return maybePruneYt(res);
  }};
  try{{
    Object.defineProperty(wrappedParse,'toString',{{value:()=>origParse.toString()}});
    Object.defineProperty(wrappedParse,'name',{{value:'parse'}});
    JSON.parse=wrappedParse;
  }}catch(_){{}}

  // 4c. Hook Response.prototype.json & Response.prototype.text for /youtubei/v1/ calls
  const YT_API_RE=/\/youtubei\/v1\/(?:player|next|browse|search)/;
  const YT_AD_NET_RE=/\/(?:youtubei\/v1\/player\/ad_break|api\/stats\/ads|pagead\/|ptracking|get_midroll_)/;

  if(window.Response&&Response.prototype){{
    const origJson=Response.prototype.json;
    const wrappedJson=async function(...args){{
      const data=await Reflect.apply(origJson,this,args);
      return maybePruneYt(data);
    }};
    try{{
      Object.defineProperty(wrappedJson,'toString',{{value:()=>origJson.toString()}});
      Response.prototype.json=wrappedJson;
    }}catch(_){{}}

    const origText=Response.prototype.text;
    const wrappedText=async function(...args){{
      const txt=await Reflect.apply(origText,this,args);
      if(window.__nvShieldsOn&&this.url&&YT_API_RE.test(this.url)&&txt&&txt[0]==='{{'){{
        try{{
          const parsed=Reflect.apply(origParse,JSON,[txt]);
          maybePruneYt(parsed);
          return JSON.stringify(parsed);
        }}catch(_){{}}
      }}
      return txt;
    }};
    try{{
      Object.defineProperty(wrappedText,'toString',{{value:()=>origText.toString()}});
      Response.prototype.text=wrappedText;
    }}catch(_){{}}
  }}

  // 4d. Short-circuit YouTube ad_break & ad-ping fetch requests cleanly with 204
  if(typeof window.fetch==='function'){{
    const origFetch=window.fetch;
    const wrappedFetch=async function(input,init){{
      if(window.__nvShieldsOn){{
        const u=typeof input==='string'?input:(input&&input.url)||'';
        if(u&&YT_AD_NET_RE.test(u)){{
          send('shield:blocked');
          return new Response('',{{status:204,statusText:'No Content'}});
        }}
        // Strip adPlaybackContext / adSignalsInfo from outgoing /youtubei/v1/player POST bodies
        if(u&&u.includes('/youtubei/v1/player')&&init&&typeof init.body==='string'&&init.body[0]==='{{'){{
          try{{
            const bodyObj=Reflect.apply(origParse,JSON,[init.body]);
            let changed=false;
            if(bodyObj&&bodyObj.playbackContext&&bodyObj.playbackContext.adPlaybackContext){{
              delete bodyObj.playbackContext.adPlaybackContext;
              changed=true;
            }}
            if(bodyObj&&bodyObj.context&&bodyObj.context.adSignalsInfo){{
              delete bodyObj.context.adSignalsInfo;
              changed=true;
            }}
            if(changed)init=Object.assign({{}},init,{{body:JSON.stringify(bodyObj)}});
          }}catch(_){{}}
        }}
      }}
      return Reflect.apply(origFetch,this,[input,init]);
    }};
    try{{
      Object.defineProperty(wrappedFetch,'toString',{{value:()=>origFetch.toString()}});
      window.fetch=wrappedFetch;
    }}catch(_){{}}
  }}

  // 4e. Instantaneous Player Ad-State Guard (fallback if client-side ad ever enters #movie_player)
  if(window===window.top){{
    let wasAd=false;
    let savedMuted=false;
    let savedRate=1;

    const handleYtPlayerState=()=>{{
      if(!window.__nvShieldsOn)return;
      ensureBaseStyles();

      // Dismiss anti-adblock enforcement dialog if ever presented
      const enf=document.querySelector('ytd-enforcement-message-view-model');
      if(enf){{
        const dlg=enf.closest('tp-yt-paper-dialog');
        if(dlg)dlg.remove();
        else enf.remove();
        document.querySelector('tp-yt-iron-overlay-backdrop')?.remove();
        const vid=document.querySelector('#movie_player video.html5-main-video');
        if(vid&&vid.paused)vid.play().catch(()=>{{}});
      }}

      const player=document.getElementById('movie_player');
      if(!player)return;
      const isAd=player.classList.contains('ad-showing')||player.classList.contains('ad-interrupting');
      const video=player.querySelector('video.html5-main-video');

      if(isAd){{
        if(video&&!wasAd){{
          wasAd=true;
          savedMuted=video.muted;
          savedRate=video.playbackRate||1;
        }}
        if(video){{
          video.muted=true;
          if(Number.isFinite(video.duration)&&video.duration>0.2){{
            try{{video.currentTime=Math.max(0,video.duration-0.05);}}catch(_){{}}
          }}
          try{{video.playbackRate=16;}}catch(_){{}}
        }}
        const skipSelectors=[
          '.ytp-skip-ad-button',
          '.ytp-ad-skip-button',
          '.ytp-ad-skip-button-modern',
          '.ytp-ad-skip-button-slot button',
          '.ytp-ad-overlay-close-button'
        ];
        for(const sel of skipSelectors){{
          const btn=player.querySelector(sel);
          if(btn){{try{{btn.click();}}catch(_){{}}}}
        }}
      }}else if(wasAd){{
        wasAd=false;
        if(video){{
          video.muted=savedMuted;
          try{{video.playbackRate=savedRate;}}catch(_){{}}
        }}
      }}
    }};

    let playerObs=null;
    const attachPlayerObserver=()=>{{
      handleYtPlayerState();
      const player=document.getElementById('movie_player');
      if(player&&!player.__nvObserved){{
        player.__nvObserved=true;
        if(playerObs)playerObs.disconnect();
        playerObs=new MutationObserver(handleYtPlayerState);
        playerObs.observe(player,{{attributes:true,attributeFilter:['class'],childList:true,subtree:true}});
      }}
    }};

    window.addEventListener('DOMContentLoaded',attachPlayerObserver);
    window.addEventListener('yt-navigate-start',ensureBaseStyles);
    window.addEventListener('yt-navigate-finish',attachPlayerObserver);
    window.addEventListener('yt-page-data-updated',attachPlayerObserver);
    setInterval(attachPlayerObserver,750);
  }}
}}

// --- 5. Generic Cosmetic DOM Class/ID Scanner (powers EasyList/uBO/ABPindo ##.class & ###id rules) ---
if(window===window.top){{
  const sentTokens=new Set();
  let scanTimer=null;
  let lastHref=location.href;

  const scanDomClassesAndIds=(forceFull)=>{{
    scanTimer=null;
    if(!window.__nvShieldsOn||!document.body)return;
    if(location.href!==lastHref){{
      lastHref=location.href;
      sentTokens.clear();
    }}
    if(forceFull)sentTokens.clear();

    const classes=[];
    const ids=[];
    const nodes=document.querySelectorAll('[id],[class]');
    const maxNodes=Math.min(nodes.length,3500);
    for(let i=0;i<maxNodes;i++){{
      const el=nodes[i];
      const id=el.id;
      if(id&&typeof id==='string'&&id.length<=80&&!sentTokens.has('#'+id)){{
        sentTokens.add('#'+id);
        ids.push(id);
        if(ids.length>=400)break;
      }}
      const cl=el.classList;
      if(cl&&cl.length){{
        for(let j=0;j<cl.length;j++){{
          const c=cl[j];
          if(c.length>=2&&c.length<=80&&!sentTokens.has('.'+c)){{
            sentTokens.add('.'+c);
            classes.push(c);
          }}
        }}
      }}
      if(classes.length>=900&&ids.length>=400)break;
    }}
    if(classes.length>0||ids.length>0){{
      send('cosmetic:dom:'+JSON.stringify({{id:TAB_ID,url:location.href,c:classes,i:ids}}));
    }}
  }};

  const scheduleScan=(delay=350)=>{{
    if(!window.__nvShieldsOn)return;
    if(scanTimer)return;
    scanTimer=setTimeout(()=>scanDomClassesAndIds(false),delay);
  }};

  window.addEventListener('DOMContentLoaded',()=>{{
    ensureBaseStyles();
    scanDomClassesAndIds(true);
    const mo=new MutationObserver(()=>scheduleScan(500));
    if(document.documentElement){{
      mo.observe(document.documentElement,{{childList:true,subtree:true}});
    }}
  }});
  window.addEventListener('load',()=>scanDomClassesAndIds(false));
  window.addEventListener('popstate',()=>{{ensureBaseStyles();scheduleScan(150);}});
}}
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_tab_init_script() {
        let js = build_tab_init_script(7, "nv_secret_123", true);
        assert!(js.contains("const TOK=\"nv_secret_123:\";"));
        assert!(js.contains("const TAB_ID=7;"));
        assert!(js.contains("window.__nvShieldsOn=true;"));
        assert!(js.contains("ytInitialPlayerResponse"));
        assert!(js.contains("ytd-ad-slot-renderer"));
        assert!(js.contains("cosmetic:dom:"));
        assert!(js.contains("{passive:true,capture:true}"));
    }
}

