//! Direct Chromium (WebView2 `ICoreWebView2`) engine integration:
//! - Native Chromium Back / Forward / Reload / Stop + `CanGoBack`/`CanGoForward` state tracking
//! - Real sub-resource network interception (`WebResourceRequested`) powered by `AdBlocker`
//! - Cosmetic CSS injection to hide in-page ad containers
use crate::adblock::AdBlocker;
use crate::browser::{omnibox, UserEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;
use wry::WebView;

#[cfg(target_os = "windows")]
use webview2_com::{
    take_pwstr, HistoryChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    WebResourceRequestedEventHandler,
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
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "fetch",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        _ => "other",
    }
}

/// Attach low-level Chromium `ICoreWebView2` hooks to a content tab WebView.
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

        // 2. Intercept external HTTP/HTTPS sub-resource requests for Ad & Tracker Blocking
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("http://*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("https://*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );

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
                // Do not block top-level main document navigations here
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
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

                let req_type = map_resource_context(ctx);
                let src_ref = if source_url.is_empty() { req_url.as_str() } else { source_url.as_str() };

                if blocker.should_block(&req_url, src_ref, req_type) {
                    if let Ok(resp) = env.CreateWebResourceResponse(
                        None,
                        403,
                        &HSTRING::from("Blocked"),
                        &HSTRING::from("Access-Control-Allow-Origin: *"),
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

pub fn inject_cosmetic_filters(webview: &WebView, blocker: &AdBlocker, page_url: &str) {
    if omnibox::is_internal(page_url) || !page_url.starts_with("http") {
        return;
    }
    let css = blocker.cosmetic_css(page_url);
    if css.is_empty() {
        return;
    }
    if let Ok(css_json) = serde_json::to_string(&css) {
        let script = format!(
            "(()=>{{if(!document.head||document.getElementById('nv-cosmetic'))return;\
             const s=document.createElement('style');s.id='nv-cosmetic';s.textContent={css_json};\
             document.head.appendChild(s);}})();"
        );
        let _ = webview.evaluate_script(&script);
    }
}
