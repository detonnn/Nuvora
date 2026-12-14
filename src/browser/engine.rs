//! Direct Chromium (WebView2 `ICoreWebView2`) engine integration:
//! - Native Chromium Back / Forward / Reload / Stop + `CanGoBack`/`CanGoForward` state tracking
//! - Real sub-resource & iframe (`subdocument`) network interception powered by `AdBlocker`
//! - Domain-specific + live DOM generic cosmetic CSS injection
use crate::adblock::AdBlocker;
use crate::browser::{omnibox, UserEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;
use wry::WebView;

#[cfg(target_os = "windows")]
use webview2_com::{
    take_pwstr, HistoryChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationStartingEventHandler, WebResourceRequestedEventHandler,
};
#[cfg(target_os = "windows")]
use windows::core::{BOOL, HSTRING, PWSTR};
#[cfg(target_os = "windows")]
use wry::WebViewExtWindows;

#[cfg(target_os = "windows")]
fn map_resource_context(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match ctx {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        // `adblock-rust` matches both XHR and `fetch()` against `$xhr`/`xmlhttprequest` rules
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

/// Attach low-level Chromium `ICoreWebView2` hooks to a content tab WebView.
/// Call this BEFORE triggering the initial external URL navigation so 100% of initial requests
/// and sub-frames are intercepted.
#[cfg(target_os = "windows")]
pub fn attach_chromium_hooks(
    tab_id: u32,
    webview: &WebView,
    blocker: Arc<AdBlocker>,
    adblock_enabled: Arc<AtomicBool>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let core = webview.webview();
    let env = webview.environment();

    unsafe {
        // 1. Track real Chromium Back/Forward history stack state
        let p_hist = proxy.clone();
        let mut hist_token = 0i64;
        let _ = core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    let mut back = BOOL(0);
                    let mut fwd = BOOL(0);
                    let _ = wv.CanGoBack(&mut back);
                    let _ = wv.CanGoForward(&mut fwd);
                    let _ = p_hist.send_event(UserEvent::HistoryState {
                        id: tab_id,
                        can_go_back: back.as_bool(),
                        can_go_forward: fwd.as_bool(),
                    });
                }
                Ok(())
            })),
            &mut hist_token,
        );

        // 2. Cancel ad `<iframe>` (`subdocument`) navigations before socket connection
        let blocker_frame = Arc::clone(&blocker);
        let enabled_frame = Arc::clone(&adblock_enabled);
        let p_frame = proxy.clone();
        let mut frame_token = 0i64;
        let _ = core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |wv, args| {
                if !enabled_frame.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let (Some(wv), Some(args)) = (wv, args) else {
                    return Ok(());
                };
                let mut uri_pw = PWSTR::null();
                if args.Uri(&mut uri_pw).is_err() {
                    return Ok(());
                }
                let frame_url = take_pwstr(uri_pw);
                if frame_url.is_empty()
                    || !frame_url.starts_with("http")
                    || omnibox::is_internal(&frame_url)
                {
                    return Ok(());
                }

                let mut src_pw = PWSTR::null();
                let source_url = if wv.Source(&mut src_pw).is_ok() {
                    take_pwstr(src_pw)
                } else {
                    String::new()
                };
                if omnibox::is_internal(&source_url) {
                    return Ok(());
                }
                let src_ref = if source_url.is_empty() {
                    frame_url.as_str()
                } else {
                    source_url.as_str()
                };

                if blocker_frame.should_block_with_method(&frame_url, src_ref, "subdocument", "GET")
                {
                    let _ = args.SetCancel(true);
                    let _ = p_frame.send_event(UserEvent::TrackerBlocked);
                }
                Ok(())
            })),
            &mut frame_token,
        );

        // 3. Intercept all external HTTP/HTTPS/WS/WSS sub-resource requests for Ad & Tracker Blocking
        for pattern in ["http://*", "https://*", "ws://*", "wss://*"] {
            let _ = core.AddWebResourceRequestedFilter(
                &HSTRING::from(pattern),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
        }

        let p_block = proxy;
        let mut req_token = 0i64;
        let _ = core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |wv, args| {
                if !adblock_enabled.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let (Some(wv), Some(args)) = (wv, args) else {
                    return Ok(());
                };
                let Ok(req) = args.Request() else {
                    return Ok(());
                };

                let mut uri_pw = PWSTR::null();
                if req.Uri(&mut uri_pw).is_err() {
                    return Ok(());
                }
                let req_url = take_pwstr(uri_pw);
                if req_url.is_empty() || omnibox::is_internal(&req_url) {
                    return Ok(());
                }

                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                let _ = args.ResourceContext(&mut ctx);

                // Distinguish top-level document navigation vs child `<iframe>` (`Sec-Fetch-Dest: iframe`)
                let mut req_type = map_resource_context(ctx);
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    let mut is_subframe = false;
                    if let Ok(headers) = req.Headers() {
                        let mut dest_pw = PWSTR::null();
                        if headers
                            .GetHeader(&HSTRING::from("Sec-Fetch-Dest"), &mut dest_pw)
                            .is_ok()
                        {
                            let dest = take_pwstr(dest_pw).to_ascii_lowercase();
                            if dest == "iframe" || dest == "frame" {
                                req_type = "subdocument";
                                is_subframe = true;
                            } else if dest == "embed" || dest == "object" {
                                req_type = "object";
                                is_subframe = true;
                            }
                        }
                    }
                    if !is_subframe {
                        return Ok(());
                    }
                }

                let mut src_pw = PWSTR::null();
                let source_url = if wv.Source(&mut src_pw).is_ok() {
                    take_pwstr(src_pw)
                } else {
                    String::new()
                };
                if omnibox::is_internal(&source_url) {
                    return Ok(());
                }

                let mut method_pw = PWSTR::null();
                let method = if req.Method(&mut method_pw).is_ok() {
                    take_pwstr(method_pw)
                } else {
                    String::new()
                };

                let src_ref = if source_url.is_empty() {
                    req_url.as_str()
                } else {
                    source_url.as_str()
                };

                if blocker.should_block_with_method(&req_url, src_ref, req_type, &method) {
                    let (status, reason) = if req_type == "ping"
                        || req_url.contains("/stats/ads")
                        || req_url.contains("/ad_break")
                        || req_url.contains("/ptracking")
                    {
                        (204, "No Content")
                    } else {
                        (403, "Blocked")
                    };
                    if let Ok(resp) = env.CreateWebResourceResponse(
                        None,
                        status,
                        &HSTRING::from(reason),
                        &HSTRING::from("Access-Control-Allow-Origin: *\r\nCache-Control: no-store"),
                    ) {
                        let _ = args.SetResponse(&resp);
                        let _ = p_block.send_event(UserEvent::TrackerBlocked);
                    }
                }
                Ok(())
            })),
            &mut req_token,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn attach_chromium_hooks(
    _tab_id: u32,
    _webview: &WebView,
    _blocker: Arc<AdBlocker>,
    _adblock_enabled: Arc<AtomicBool>,
    _proxy: EventLoopProxy<UserEvent>,
) {
}

pub fn go_back(webview: &WebView) {
    #[cfg(target_os = "windows")]
    unsafe {
        let _ = webview.webview().GoBack();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = webview.evaluate_script("history.back()");
}

pub fn go_forward(webview: &WebView) {
    #[cfg(target_os = "windows")]
    unsafe {
        let _ = webview.webview().GoForward();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = webview.evaluate_script("history.forward()");
}

pub fn reload(webview: &WebView) {
    #[cfg(target_os = "windows")]
    unsafe {
        let _ = webview.webview().Reload();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = webview.evaluate_script("location.reload()");
}

pub fn stop(webview: &WebView) {
    #[cfg(target_os = "windows")]
    unsafe {
        let _ = webview.webview().Stop();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = webview.evaluate_script("window.stop()");
}

fn upsert_style_tag(webview: &WebView, style_id: &str, css: &str) {
    if css.is_empty() {
        return;
    }
    let (Ok(id_json), Ok(css_json)) =
        (serde_json::to_string(style_id), serde_json::to_string(css))
    else {
        return;
    };
    let script = format!(
        "(()=>{{if(window.__nvShieldsOn===false)return;\
         const root=document.head||document.documentElement;if(!root)return;\
         let s=document.getElementById({id_json});\
         if(!s){{s=document.createElement('style');s.id={id_json};root.appendChild(s);}}\
         if(s.textContent!=={css_json})s.textContent={css_json};}})();"
    );
    let _ = webview.evaluate_script(&script);
}

pub fn inject_cosmetic_filters(webview: &WebView, blocker: &AdBlocker, page_url: &str) {
    if omnibox::is_internal(page_url) || !page_url.starts_with("http") {
        return;
    }
    let css = blocker.cosmetic_css(page_url);
    upsert_style_tag(webview, "nv-cosmetic", &css);
}

pub fn inject_dom_cosmetic_filters(
    webview: &WebView,
    blocker: &AdBlocker,
    page_url: &str,
    classes: &[String],
    ids: &[String],
) {
    if omnibox::is_internal(page_url) || !page_url.starts_with("http") {
        return;
    }
    let css = blocker.cosmetic_css_for_dom(page_url, classes, ids);
    upsert_style_tag(webview, "nv-dom-cosmetic", &css);
}

pub fn set_tab_shields_enabled(webview: &WebView, enabled: bool) {
    let lit = if enabled { "true" } else { "false" };
    let _ = webview.evaluate_script(&format!(
        "window.__nvSetShields&&window.__nvSetShields({lit});"
    ));
}
