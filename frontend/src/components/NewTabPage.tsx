import React, { useEffect, useRef, useState } from 'react';
import type { AppSettings, SearchEngineId, SuggestionItem } from '../types/browser';
import { DEFAULT_SETTINGS, getFaviconUrl } from '../bridge/ipc';
import {
  ClockIcon,
  CloseIcon,
  GlobeIcon,
  ImageIcon,
  PlusIcon,
  SearchIcon,
  SettingsIcon,
  StarIcon,
} from './Icons';
import { WelcomeModal } from './WelcomeModal';

interface SiteTile {
  n: string;
  u: string;
}

interface WallpaperConfig {
  type: 'preset' | 'custom';
  val: string;
  name?: string;
}

const DEFAULT_SITES: SiteTile[] = [
  { n: 'YouTube', u: 'https://www.youtube.com/' },
  { n: 'Google', u: 'https://www.google.com/' },
  { n: 'GitHub', u: 'https://github.com/' },
  { n: 'Gemini', u: 'https://gemini.google.com/' },
  { n: 'Claude', u: 'https://claude.ai/' },
  { n: 'Reddit', u: 'https://www.reddit.com/' },
];

const WALLPAPERS = [
  { id: 'dunes', name: 'Sahara Dusk', img: 'url("/wallpapers/dunes.jpg")' },
  { id: 'alps', name: 'Blue Hour Alps', img: 'url("/wallpapers/alps.jpg")' },
  { id: 'ocean', name: 'Twilight Coast', img: 'url("/wallpapers/ocean.jpg")' },
  { id: 'city', name: 'Midnight Skyline', img: 'url("/wallpapers/city.jpg")' },
  { id: 'minimal', name: 'Matte Obsidian', img: 'linear-gradient(160deg,#121318,#191b22)' },
];

const SEARCH_URLS: Record<SearchEngineId, string> = {
  google: 'https://www.google.com/search?q=',
  duckduckgo: 'https://duckduckgo.com/?q=',
  brave: 'https://search.brave.com/search?q=',
  bing: 'https://www.bing.com/search?q=',
};

export const NewTabPage: React.FC = () => {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [showWelcome, setShowWelcome] = useState(false);
  const [sites, setSites] = useState<SiteTile[]>(() => {
    try {
      const raw = localStorage.getItem('nuvora_sites');
      if (raw) return JSON.parse(raw);
    } catch {}
    return DEFAULT_SITES;
  });
  const [wp, setWp] = useState<WallpaperConfig>(() => {
    try {
      const raw = localStorage.getItem('nuvora_wp');
      if (raw) return JSON.parse(raw);
    } catch {}
    return { type: 'preset', val: 'dunes' };
  });

  const [query, setQuery] = useState('');
  const [suggestions, setSuggestions] = useState<SuggestionItem[]>([]);
  const [selIdx, setSelIdx] = useState(-1);
  const [searchFocused, setSearchFocused] = useState(false);
  const pollTimerRef = useRef<number | null>(null);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [customUrl, setCustomUrl] = useState('');
  const [modalOpen, setModalOpen] = useState(false);
  const [scName, setScName] = useState('');
  const [scUrl, setScUrl] = useState('');

  useEffect(() => {
    fetch('/api/settings')
      .then((r) => r.json())
      .then((cfg: AppSettings) => {
        const merged = { ...DEFAULT_SETTINGS, ...cfg };
        setSettings(merged);
        if (cfg.onboarding_completed === false) {
          setShowWelcome(true);
        }
      })
      .catch(() => {});
  }, []);

  const fetchSuggestions = (q: string) => {
    if (!settings.autocomplete) {
      setSuggestions([]);
      return;
    }
    const loadOnce = () => {
      fetch(`/api/suggest?q=${encodeURIComponent(q)}`)
        .then((r) => r.json())
        .then((items: SuggestionItem[]) => setSuggestions(items || []))
        .catch(() => {});
    };
    loadOnce();
    if (pollTimerRef.current) window.clearTimeout(pollTimerRef.current);
    if (q.trim().length >= 2) {
      pollTimerRef.current = window.setTimeout(loadOnce, 180);
    }
  };

  const completeOnboarding = async () => {
    setShowWelcome(false);
    try {
      const latest: AppSettings = await fetch('/api/settings').then((r) => r.json());
      const next = { ...DEFAULT_SETTINGS, ...latest, onboarding_completed: true };
      setSettings(next);
      await fetch('/api/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(next),
      });
    } catch {}
  };

  const saveSites = (next: SiteTile[]) => {
    setSites(next);
    try {
      localStorage.setItem('nuvora_sites', JSON.stringify(next));
    } catch {}
  };

  const saveWp = (next: WallpaperConfig) => {
    setWp(next);
    try {
      localStorage.setItem('nuvora_wp', JSON.stringify(next));
    } catch {}
  };

  const navigateRawInput = (raw: string) => {
    const v = raw.trim();
    if (!v) return;
    if (/^(https?:\/\/|http:\/\/brows\.internal)/i.test(v)) {
      window.location.href = v;
      return;
    }
    if (v.startsWith('nuvora://') || v.startsWith('brows://')) {
      const page = v.replace(/^(nuvora|brows):\/\//i, '').replace(/\/+$/, '');
      window.location.href = `http://brows.internal/${page || 'newtab'}`;
      return;
    }
    if (!/\s/.test(v) && (v.includes('.') || v.startsWith('localhost'))) {
      window.location.href = /^https?:\/\//i.test(v) ? v : `https://${v}`;
    } else {
      const prefix = SEARCH_URLS[settings.search_engine] || SEARCH_URLS.google;
      window.location.href = prefix + encodeURIComponent(v);
    }
  };

  const pickSuggestion = (item: SuggestionItem) => {
    setSearchFocused(false);
    if (item.command) {
      if (item.command === 'open:settings') {
        window.location.href = 'http://brows.internal/settings';
      } else if (item.command === 'open:history') {
        window.location.href = 'http://brows.internal/history';
      } else if (item.command === 'open:bookmarks') {
        window.location.href = 'http://brows.internal/bookmarks';
      } else {
        navigateRawInput(item.value);
      }
      return;
    }
    navigateRawInput(item.value);
  };

  const handleSearch = (e: React.FormEvent) => {
    e.preventDefault();
    if (selIdx >= 0 && selIdx < suggestions.length) {
      pickSuggestion(suggestions[selIdx]);
      return;
    }
    navigateRawInput(query);
  };

  const handleSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (!suggestions.length) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      const next = (selIdx + 1) % suggestions.length;
      setSelIdx(next);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const next = selIdx <= 0 ? suggestions.length - 1 : selIdx - 1;
      setSelIdx(next);
    } else if (e.key === 'Escape') {
      setSearchFocused(false);
      setSelIdx(-1);
    }
  };

  const handleAddSite = (e: React.FormEvent) => {
    e.preventDefault();
    const n = scName.trim();
    let u = scUrl.trim();
    if (!n || !u) return;
    if (!/^https?:\/\//i.test(u)) u = `https://${u}`;
    saveSites([...sites, { n, u }]);
    setScName('');
    setScUrl('');
    setModalOpen(false);
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    if (!f) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        saveWp({ type: 'custom', val: reader.result, name: f.name });
      }
    };
    reader.readAsDataURL(f);
  };

  const activePreset = WALLPAPERS.find((w) => w.id === wp.val) || WALLPAPERS[0];
  const bgImage = wp.type === 'custom' && wp.val ? `url("${wp.val}")` : activePreset.img;
  const wpLabel = wp.type === 'custom' && wp.val ? wp.name || 'Custom Background' : activePreset.name;

  const blocked = settings.trackers_blocked || 0;
  const kb = blocked * 32;
  const bwSaved = kb >= 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb} KB`;
  const sec = Math.round(blocked * 0.05);
  const timeSaved = sec >= 60 ? `${Math.round(sec / 60)} min` : `${sec}s`;

  const isBlank = settings.newtab_shows === 'blank';
  const showDropdown = searchFocused && suggestions.length > 0;

  return (
    <div className="relative h-screen w-screen overflow-hidden bg-[#101115] text-[#f1f3f5] select-none">
      {!isBlank && (
        <div
          className="fixed inset-0 bg-cover bg-center transition-all duration-300 z-0 after:content-[''] after:absolute after:inset-0 after:bg-gradient-to-b after:from-[#0a0b0e]/40 after:via-[#0a0b0e]/20 after:to-[#0a0b0e]/75"
          style={{ backgroundImage: bgImage }}
        />
      )}

      <div className="relative z-10 h-full flex flex-col justify-between px-7 py-5">
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={() => setDrawerOpen((o) => !o)}
            title="Customize background"
            className="w-[34px] h-[34px] rounded-[9px] border border-white/10 bg-[#121318]/55 backdrop-blur-md text-[#dfe2e8] hover:bg-[#22242c]/85 hover:border-white/20 grid place-items-center transition-colors"
          >
            <ImageIcon className="w-4 h-4" />
          </button>
          <a
            href="http://brows.internal/settings"
            title="Browser settings"
            className="w-[34px] h-[34px] rounded-[9px] border border-white/10 bg-[#121318]/55 backdrop-blur-md text-[#dfe2e8] hover:bg-[#22242c]/85 hover:border-white/20 grid place-items-center transition-colors"
          >
            <SettingsIcon className="w-4 h-4" />
          </a>
        </div>

        {!isBlank && (
          <div className="flex flex-col items-center gap-7 -mt-9">
            <div className="flex flex-wrap justify-center gap-3.5 max-w-[660px]">
              {sites.map((site, idx) => {
                let host = '';
                try {
                  host = new URL(site.u).hostname;
                } catch {}
                return (
                  <a
                    key={`${site.u}-${idx}`}
                    href={site.u}
                    className="group relative flex flex-col items-center gap-2 w-[74px] text-[#e8eaed] no-underline"
                  >
                    <div className="w-[52px] h-[52px] rounded-[13px] bg-[#181a20]/75 backdrop-blur-md border border-white/10 grid place-items-center transition-all group-hover:-translate-y-0.5 group-hover:bg-[#262932]/90 group-hover:border-white/20">
                      {host && (
                        <img
                          src={`https://www.google.com/s2/favicons?domain=${encodeURIComponent(host)}&sz=64`}
                          alt=""
                          className="w-6 h-6 rounded-[5px]"
                        />
                      )}
                    </div>
                    <span className="text-[11.5px] text-white/90 truncate max-w-[74px]">{site.n}</span>
                    <button
                      type="button"
                      title="Remove shortcut"
                      onClick={(ev) => {
                        ev.preventDefault();
                        ev.stopPropagation();
                        saveSites(sites.filter((_, i) => i !== idx));
                      }}
                      className="hidden group-hover:grid absolute -top-1 right-1.5 w-[18px] h-[18px] rounded-full border border-white/20 bg-[#181a20] text-[#bbb] hover:text-white hover:bg-[#2c2f3a] text-[11px] place-items-center"
                    >
                      &times;
                    </button>
                  </a>
                );
              })}

              {sites.length < 10 && (
                <button
                  type="button"
                  onClick={() => setModalOpen(true)}
                  className="group flex flex-col items-center gap-2 w-[74px] text-[#e8eaed]"
                >
                  <div className="w-[52px] h-[52px] rounded-[13px] bg-[#181a20]/75 backdrop-blur-md border border-white/10 grid place-items-center transition-all group-hover:-translate-y-0.5 group-hover:bg-[#262932]/90 group-hover:border-white/20">
                    <PlusIcon className="w-4 h-4" />
                  </div>
                  <span className="text-[11.5px] text-white/90">Add site</span>
                </button>
              )}
            </div>

            <div className="relative w-[min(540px,88vw)] z-20">
              <form
                onSubmit={handleSearch}
                className="w-full h-[44px] rounded-xl bg-[#16181e]/85 backdrop-blur-xl border border-white/12 focus-within:border-[#a5b4fc] focus-within:bg-[#12141a]/95 flex items-center px-3.5 gap-3 shadow-[0_12px_32px_rgba(0,0,0,0.32)] transition-colors"
              >
                <img src="/logo.png" alt="" className="w-[19px] h-[19px] shrink-0" />
                <input
                  value={query}
                  onChange={(e) => {
                    const next = e.target.value;
                    setQuery(next);
                    setSelIdx(-1);
                    setSearchFocused(true);
                    fetchSuggestions(next);
                  }}
                  onFocus={() => {
                    setSearchFocused(true);
                    fetchSuggestions(query);
                  }}
                  onBlur={() => {
                    window.setTimeout(() => setSearchFocused(false), 120);
                  }}
                  onKeyDown={handleSearchKeyDown}
                  autoComplete="off"
                  spellCheck={false}
                  placeholder="Ask anything, find anything..."
                  className="flex-1 bg-transparent border-0 outline-none text-[#f3f4f6] text-[14px] placeholder:text-gray-400"
                />
              </form>

              {showDropdown && (
                <div className="nv-pop-enter absolute left-0 right-0 top-[50px] bg-[#15171f]/96 backdrop-blur-xl border border-white/14 rounded-xl p-1.5 shadow-[0_20px_48px_rgba(0,0,0,0.55)] flex flex-col gap-0.5 max-h-[290px] overflow-y-auto">
                  {suggestions.map((item, idx) => {
                    const active = idx === selIdx;
                    const fav = item.value.startsWith('http') ? getFaviconUrl(item.value) : null;
                    return (
                      <button
                        key={`${item.kind}-${item.title}-${idx}`}
                        type="button"
                        onMouseDown={(ev) => {
                          ev.preventDefault();
                          pickSuggestion(item);
                        }}
                        className={`w-full h-[38px] px-2.5 rounded-lg flex items-center gap-2.5 text-left transition-colors ${
                          active
                            ? 'bg-[#a5b4fc]/18 text-white'
                            : 'text-[#e3e6ee] hover:bg-white/[0.07]'
                        }`}
                      >
                        <div className="w-6 h-6 rounded-md bg-white/[0.05] grid place-items-center shrink-0">
                          {item.kind === 'search' ? (
                            <SearchIcon className="w-3.5 h-3.5 text-[#9ca3b4]" />
                          ) : item.kind === 'command' ? (
                            <SettingsIcon className="w-3.5 h-3.5 text-[#a5b4fc]" />
                          ) : item.kind === 'bookmark' ? (
                            <StarIcon filled className="w-3.5 h-3.5 text-[#a5b4fc]" />
                          ) : fav ? (
                            <img src={fav} alt="" className="w-3.5 h-3.5 rounded-[3px]" />
                          ) : item.kind === 'history' ? (
                            <ClockIcon className="w-3.5 h-3.5 text-[#9ca3b4]" />
                          ) : (
                            <GlobeIcon className="w-3.5 h-3.5 text-[#9ca3b4]" />
                          )}
                        </div>
                        <span className="text-[13px] font-medium truncate">{item.title}</span>
                        <span className="text-[11.5px] text-[#8a909f] truncate">
                          &mdash; {item.subtitle}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        )}

        {!isBlank && (
          <div className="flex justify-between items-end gap-4">
            <div className="bg-[#101116]/65 backdrop-blur-md border border-white/10 rounded-xl px-5 py-3.5">
              <div className="text-[10.5px] font-semibold tracking-wider text-white/55 mb-2">
                SHIELDS STATS
              </div>
              <div className="flex gap-7">
                <div>
                  <div className="text-[21px] font-semibold tracking-tight text-rose-400">
                    {blocked.toLocaleString()}
                  </div>
                  <div className="text-[11px] text-white/60 mt-0.5">Trackers &amp; ads blocked</div>
                </div>
                <div>
                  <div className="text-[21px] font-semibold tracking-tight text-[#a5b4fc]">{bwSaved}</div>
                  <div className="text-[11px] text-white/60 mt-0.5">Bandwidth saved</div>
                </div>
                <div>
                  <div className="text-[21px] font-semibold tracking-tight text-gray-200">{timeSaved}</div>
                  <div className="text-[11px] text-white/60 mt-0.5">Time saved</div>
                </div>
              </div>
            </div>

            <div className="text-[11.5px] text-white/55">{wpLabel}</div>
          </div>
        )}
      </div>

      {drawerOpen && (
        <div className="fixed right-6 top-[62px] w-[328px] bg-[#16181e]/95 backdrop-blur-xl border border-white/12 rounded-2xl p-4 z-20 shadow-2xl">
          <div className="flex justify-between items-center mb-3 text-[13px] font-semibold">
            <span>Background Image</span>
            <button
              type="button"
              onClick={() => setDrawerOpen(false)}
              className="w-[26px] h-[26px] rounded-lg border border-white/10 bg-white/5 hover:bg-white/10 grid place-items-center"
            >
              <CloseIcon className="w-3.5 h-3.5" />
            </button>
          </div>

          <div className="grid grid-cols-3 gap-2 mb-3.5">
            {WALLPAPERS.map((w) => {
              const active = wp.type !== 'custom' && wp.val === w.id;
              return (
                <button
                  key={w.id}
                  type="button"
                  onClick={() => saveWp({ type: 'preset', val: w.id })}
                  style={{ backgroundImage: w.img }}
                  className={`h-[56px] rounded-lg bg-cover bg-center relative overflow-hidden border-2 transition-colors ${
                    active ? 'border-[#a5b4fc]' : 'border-transparent hover:border-white/25'
                  }`}
                >
                  <span className="absolute inset-x-0 bottom-0 px-1.5 py-0.5 text-[10px] text-gray-100 bg-gradient-to-t from-black/80 to-transparent text-left">
                    {w.name.split(' ')[0]}
                  </span>
                </button>
              );
            })}
          </div>

          <div className="h-px bg-white/10 my-3" />
          <div className="text-[11.5px] text-gray-400 mb-1.5">
            Custom background (Upload or Image URL)
          </div>
          <input
            value={customUrl}
            onChange={(e) => setCustomUrl(e.target.value)}
            placeholder="https://example.com/wallpaper.jpg"
            className="w-full h-8 rounded-[7px] border border-white/15 bg-black/30 text-white px-2.5 text-[12px] outline-none focus:border-[#a5b4fc]"
          />
          <div className="flex gap-2 mt-2">
            <button
              type="button"
              onClick={() => {
                const u = customUrl.trim();
                if (u) saveWp({ type: 'custom', val: u, name: 'Custom Image' });
              }}
              className="flex-1 h-8 rounded-[7px] bg-[#a5b4fc] text-[#111318] font-semibold text-[12px] hover:bg-[#b8c4fd] transition-colors"
            >
              Apply URL
            </button>
            <label className="flex-1 h-8 rounded-[7px] border border-white/15 bg-white/[0.06] hover:bg-white/[0.12] text-gray-200 text-[12px] grid place-items-center cursor-pointer transition-colors">
              Upload Image
              <input type="file" accept="image/*" hidden onChange={handleFileUpload} />
            </label>
          </div>

          <div className="h-px bg-white/10 my-3" />
          <a
            href="http://brows.internal/settings"
            className="w-full h-8 rounded-[7px] border border-white/15 bg-white/[0.06] hover:bg-white/[0.12] text-gray-200 text-[12px] grid place-items-center no-underline transition-colors"
          >
            Open Full Browser Settings
          </a>
        </div>
      )}

      {modalOpen && (
        <div className="fixed inset-0 bg-black/55 z-30 grid place-items-center">
          <form
            onSubmit={handleAddSite}
            className="w-[320px] bg-[#1a1c22] border border-[#2e313c] rounded-xl p-4.5 flex flex-col gap-2.5"
          >
            <h4 className="text-[14px] font-semibold mb-0.5">Add shortcut</h4>
            <input
              value={scName}
              onChange={(e) => setScName(e.target.value)}
              placeholder="Name (e.g. YouTube)"
              required
              className="w-full h-8 rounded-[7px] border border-white/15 bg-black/30 text-white px-2.5 text-[12px] outline-none focus:border-[#a5b4fc]"
            />
            <input
              value={scUrl}
              onChange={(e) => setScUrl(e.target.value)}
              placeholder="URL (e.g. youtube.com)"
              required
              className="w-full h-8 rounded-[7px] border border-white/15 bg-black/30 text-white px-2.5 text-[12px] outline-none focus:border-[#a5b4fc]"
            />
            <div className="flex gap-2 mt-1">
              <button
                type="button"
                onClick={() => setModalOpen(false)}
                className="flex-1 h-8 rounded-[7px] border border-white/15 bg-white/[0.06] hover:bg-white/[0.12] text-gray-200 text-[12px]"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="flex-1 h-8 rounded-[7px] bg-[#a5b4fc] text-[#111318] font-semibold text-[12px]"
              >
                Save
              </button>
            </div>
          </form>
        </div>
      )}

      {showWelcome && (
        <WelcomeModal mode="first-run" onComplete={completeOnboarding} />
      )}
    </div>
  );
};
