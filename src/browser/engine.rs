//! Direct Chromium (WebView2 `ICoreWebView2`) engine integration:
//! - Native Chromium Back / Forward / Reload / Stop + `CanGoBack`/`CanGoForward` state tracking
//! - Native HTML5 Fullscreen (`ContainsFullScreenElementChanged`) & DevTools (`OpenDevToolsWindow`)
//! - Native Win32 `AcceleratorKeyPressed` browser shortcuts across all UI & content WebViews
//! - Real sub-resource & iframe (`subdocument`) network interception powered by `AdBlocker`
//! - Domain-specific + live DOM generic cosmetic CSS injection
use crate::adblock::AdBlocker;
use crate::browser::{omnibox, UserEvent};
use crate::storage::Storage;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;
use wry::WebView;

#[cfg(target_os = "windows")]
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, BytesReceivedChangedEventHandler,
    ContainsFullScreenElementChangedEventHandler, DownloadStartingEventHandler,
    HistoryChangedEventHandler, Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, StateChangedEventHandler, WebResourceRequestedEventHandler,
    WindowCloseRequestedEventHandler,
};
#[cfg(target_os = "windows")]
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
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

/// Maps a Win32 Virtual-Key + modifier state to `Some(optional_ipc_command)`.
///
/// Returning `Some(Some(cmd))` marks the accelerator handled by Nuvora and dispatches `cmd`.
/// Returning `Some(None)` marks the accelerator handled (e.g., suppressing key auto-repeat on a toggle)
/// without dispatching a duplicate command.
/// Returning `None` leaves `Handled = false` so Chromium / the web page processes the key natively.
pub fn map_win32_shortcut(
    vk: u32,
    ctrl: bool,
    shift: bool,
    alt: bool,
    repeat: bool,
    is_ui_surface: bool,
) -> Option<Option<&'static str>> {
    let once = |cmd: &'static str| -> Option<Option<&'static str>> {
        if repeat {
            Some(None)
        } else {
            Some(Some(cmd))
        }
    };
    let repeatable = |cmd: &'static str| -> Option<Option<&'static str>> { Some(Some(cmd)) };

    // 1. Unmodified Function Keys
    if !ctrl && !alt && !shift {
        return match vk {
            0x74 => once("reload"),     // F5
            0x75 => once("focus_url"),  // F6
            0x7A => once("fullscreen"), // F11
            0x7B => once("devtools"),   // F12
            _ => None,
        };
    }

    // 2. Alt + Key navigation shortcuts (never AltGr = Ctrl+Alt)
    if alt && !ctrl && !shift {
        return match vk {
            0x44 => once("focus_url"), // Alt+D
            0x25 => once("back"),      // Alt+Left
            0x27 => once("fwd"),       // Alt+Right
            0x24 => once("home"),      // Alt+Home
            _ => None,
        };
    }

    // 3. Ctrl + Shift shortcuts
    if ctrl && shift && !alt {
        return match vk {
            0x49 | 0x4A | 0x43 => once("devtools"),     // Ctrl+Shift+I / J / C
            0x54 => once("reopen"),                     // Ctrl+Shift+T
            0x4E => once("newp"),                       // Ctrl+Shift+N
            0x42 => once("bmbar:toggle"),               // Ctrl+Shift+B
            0x4F => once("open:bookmarks"),             // Ctrl+Shift+O
            0x52 => once("reload"),                     // Ctrl+Shift+R
            0x09 => repeatable("tab:prev"),             // Ctrl+Shift+Tab
            0x2E => once("clear:data"),                 // Ctrl+Shift+Delete
            0xBB | 0x6B => repeatable("zoom:in"),       // Ctrl+Shift+= (+)
            0xBD | 0x6D => repeatable("zoom:out"),      // Ctrl+Shift+- (_)
            _ => None,
        };
    }

    // 4. Ctrl shortcuts (without Alt or Shift)
    if ctrl && !shift && !alt {
        return match vk {
            0x54 => once("new"),                  // Ctrl+T
            0x4E => once("newwin"),               // Ctrl+N
            0x57 | 0x73 => once("key_close"),     // Ctrl+W / Ctrl+F4
            0x09 | 0x22 => repeatable("tab:next"),// Ctrl+Tab / Ctrl+PageDown
            0x21 => repeatable("tab:prev"),       // Ctrl+PageUp
            0x4C => once("focus_url"),            // Ctrl+L
            0x52 | 0x74 => once("reload"),        // Ctrl+R / Ctrl+F5
            0x48 => once("open:history"),         // Ctrl+H
            0x4A => once("downloads"),            // Ctrl+J
            0x44 => once("bookmark:toggle"),      // Ctrl+D
            0x42 => once("open:bookmarks"),       // Ctrl+B
            0xBC => once("open:settings"),        // Ctrl+,
            0x50 if is_ui_surface => once("print"), // Ctrl+P from top bar -> print active tab
            0xBB | 0x6B => repeatable("zoom:in"), // Ctrl+= / Ctrl+NumpadAdd
            0xBD | 0x6D => repeatable("zoom:out"),// Ctrl+- / Ctrl+NumpadSubtract
            0x30 | 0x60 => once("zoom:reset"),    // Ctrl+0 / Ctrl+Numpad0
            0x31 => once("tab:idx:1"),
            0x32 => once("tab:idx:2"),
            0x33 => once("tab:idx:3"),
            0x34 => once("tab:idx:4"),
            0x35 => once("tab:idx:5"),
            0x36 => once("tab:idx:6"),
            0x37 => once("tab:idx:7"),
            0x38 => once("tab:idx:8"),
            0x39 => once("tab:idx:9"),
            _ => None,
        };
    }

    None
}

/// Attach native Win32 `AcceleratorKeyPressed` shortcut handling to any WebView2 controller
/// (both Nuvora UI surfaces and content tabs) so `F11`, `F12`, `Ctrl+T`, `Ctrl+W`, etc. work
/// reliably regardless of which child WebView holds focus.
#[cfg(target_os = "windows")]
pub fn attach_accelerator_shortcuts(
    webview: &WebView,
    proxy: EventLoopProxy<UserEvent>,
    is_ui_surface: bool,
) {
    let controller = webview.controller();
    unsafe {
        let mut accel_token = 0i64;
        let _ = controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP;
                if args.KeyEventKind(&mut kind).is_err() {
                    return Ok(());
                }
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }

                let mut vk = 0u32;
                if args.VirtualKey(&mut vk).is_err() {
                    return Ok(());
                }
                let mut lparam = 0i32;
                let _ = args.KeyEventLParam(&mut lparam);
                let repeat = (lparam & 0x4000_0000) != 0;

                let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
                let alt = (GetKeyState(0x12) as u16 & 0x8000) != 0;

                // Allow Escape to close popup menu / exit F11 browser fullscreen when appropriate
                // WITHOUT swallowing Escape from the page (so HTML5 video fullscreen & modals work natively).
                if vk == 0x1B && !ctrl && !alt && !shift && !repeat {
                    let _ = proxy.send_event(UserEvent::EscapeKey);
                }

                if let Some(maybe_cmd) =
                    map_win32_shortcut(vk, ctrl, shift, alt, repeat, is_ui_surface)
                {
                    let _ = args.SetHandled(true);
                    if let Some(cmd) = maybe_cmd {
                        let _ = proxy.send_event(UserEvent::Ipc(cmd.to_string()));
                    }
                }
                Ok(())
            })),
            &mut accel_token,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn attach_accelerator_shortcuts(
    _webview: &WebView,
    _proxy: EventLoopProxy<UserEvent>,
    _is_ui_surface: bool,
) {
}

#[cfg(target_os = "windows")]
static DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg(target_os = "windows")]
static POPUP_REQ_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupDecision {
    Deny,
    ControlledPopup,
    NewTab,
}

/// Returns true when a URL looks like a common OAuth / SSO authentication endpoint
/// where preserving `window.opener` and `postMessage` is critical.
pub fn is_oauth_like_url(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let path = u.path().to_ascii_lowercase();
    if host == "accounts.google.com"
        || host == "login.microsoftonline.com"
        || host == "login.live.com"
        || host == "appleid.apple.com"
        || host == "github.com" && (path.starts_with("/login/oauth") || path.starts_with("/session"))
        || host == "discord.com" && path.starts_with("/oauth2")
        || host.ends_with(".auth0.com")
        || host.ends_with(".firebaseapp.com") && path.starts_with("/__/auth")
    {
        return true;
    }
    path.contains("/oauth2/")
        || path.contains("/oauth/")
        || path.contains("/signin/oauth")
        || path.contains("/__/auth/handler")
}

/// Classifies a WebView2 `NewWindowRequested` request into Deny, ControlledPopup, or NewTab.
pub fn classify_popup_request(
    uri: &str,
    is_user_initiated: bool,
    has_explicit_size: bool,
    is_allowed_content: bool,
    blocked_by_adblock: bool,
) -> PopupDecision {
    if !is_user_initiated {
        return PopupDecision::Deny;
    }
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:blank") {
        return PopupDecision::ControlledPopup;
    }
    if !is_allowed_content || blocked_by_adblock {
        return PopupDecision::Deny;
    }
    if has_explicit_size || is_oauth_like_url(trimmed) {
        return PopupDecision::ControlledPopup;
    }
    PopupDecision::NewTab
}

/// Clamps requested popup dimensions to safe, readable window bounds.
pub fn clamp_popup_size(requested_w: u32, requested_h: u32) -> (f64, f64) {
    let w = if requested_w > 0 {
        (requested_w as f64).clamp(400.0, 1280.0)
    } else {
        520.0
    };
    let h = if requested_h > 0 {
        (requested_h as f64).clamp(460.0, 920.0)
    } else {
        680.0
    };
    (w, h)
}

#[cfg(target_os = "windows")]
struct PendingPopupRequest {
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

#[cfg(target_os = "windows")]
thread_local! {
    static PENDING_POPUPS: RefCell<HashMap<u64, PendingPopupRequest>> = RefCell::new(HashMap::new());
}

#[cfg(target_os = "windows")]
pub fn fulfill_pending_popup(req_id: u64, popup_webview: Option<&WebView>) {
    let pending = PENDING_POPUPS.with(|map| map.borrow_mut().remove(&req_id));
    let Some(req) = pending else { return };
    unsafe {
        if let Some(wv) = popup_webview {
            let core = wv.webview();
            let _ = req.args.SetNewWindow(&core);
            let _ = req.args.SetHandled(true);
        } else {
            let _ = req.args.SetHandled(true);
        }
        let _ = req.deferral.Complete();
    }
}

#[cfg(target_os = "windows")]
pub fn drain_pending_popups() {
    let pending: Vec<PendingPopupRequest> =
        PENDING_POPUPS.with(|map| map.borrow_mut().drain().map(|(_, v)| v).collect());
    for req in pending {
        unsafe {
            let _ = req.args.SetHandled(true);
            let _ = req.deferral.Complete();
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn fulfill_pending_popup(_req_id: u64, _popup_webview: Option<&WebView>) {}

#[cfg(not(target_os = "windows"))]
pub fn drain_pending_popups() {}

/// Attach close & adblock hooks to a controlled popup WebView.
/// Intentionally does NOT attach trusted internal APIs, IPC credentials, or tokens.
#[cfg(target_os = "windows")]
pub fn attach_popup_hooks(
    popup_id: u32,
    webview: &WebView,
    blocker: Arc<AdBlocker>,
    adblock_enabled: Arc<AtomicBool>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let core = webview.webview();
    let env = webview.environment();
    unsafe {
        let p_close = proxy.clone();
        let mut close_token = 0i64;
        let _ = core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = p_close.send_event(UserEvent::ClosePopupWindow { popup_id });
                Ok(())
            })),
            &mut close_token,
        );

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
                let req_type = map_resource_context(ctx);
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    return Ok(());
                }
                let mut src_pw = PWSTR::null();
                let source_url = if wv.Source(&mut src_pw).is_ok() {
                    take_pwstr(src_pw)
                } else {
                    String::new()
                };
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
                    if let Ok(resp) = env.CreateWebResourceResponse(
                        None,
                        403,
                        &HSTRING::from("Blocked"),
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
pub fn attach_popup_hooks(
    _popup_id: u32,
    _webview: &WebView,
    _blocker: Arc<AdBlocker>,
    _adblock_enabled: Arc<AtomicBool>,
    _proxy: EventLoopProxy<UserEvent>,
) {
}

#[cfg(target_os = "windows")]
pub fn attach_new_window_handler(
    tab_id: u32,
    private: bool,
    webview: &WebView,
    blocker: Arc<AdBlocker>,
    adblock_enabled: Arc<AtomicBool>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let core = webview.webview();
    unsafe {
        let mut token = 0i64;
        let _ = core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut uri_pw = PWSTR::null();
                let uri = if args.Uri(&mut uri_pw).is_ok() {
                    take_pwstr(uri_pw)
                } else {
                    String::new()
                };
                let mut user_initiated = BOOL(0);
                let _ = args.IsUserInitiated(&mut user_initiated);

                let mut has_size = false;
                let mut req_w = 0u32;
                let mut req_h = 0u32;
                if let Ok(features) = args.WindowFeatures() {
                    let mut hs = BOOL(0);
                    if features.HasSize(&mut hs).is_ok() && hs.as_bool() {
                        has_size = true;
                        let _ = features.Width(&mut req_w);
                        let _ = features.Height(&mut req_h);
                    }
                }

                let opener_url = wv
                    .as_ref()
                    .and_then(|w| {
                        let mut src_pw = PWSTR::null();
                        w.Source(&mut src_pw).ok().map(|_| take_pwstr(src_pw))
                    })
                    .unwrap_or_default();

                let is_allowed = super::is_allowed_content_navigation(&uri);
                let blocked_by_adblock = adblock_enabled.load(Ordering::Relaxed)
                    && !uri.is_empty()
                    && !uri.eq_ignore_ascii_case("about:blank")
                    && blocker.should_block_popup(&uri, &opener_url);

                match classify_popup_request(
                    &uri,
                    user_initiated.as_bool(),
                    has_size,
                    is_allowed,
                    blocked_by_adblock,
                ) {
                    PopupDecision::Deny => {
                        if blocked_by_adblock {
                            let _ = proxy.send_event(UserEvent::TrackerBlocked);
                        }
                        let _ = args.SetHandled(true);
                    }
                    PopupDecision::NewTab => {
                        let _ = args.SetHandled(true);
                        let _ = proxy.send_event(UserEvent::OpenPopupTab {
                            opener_id: tab_id,
                            url: uri,
                            private,
                            trusted: false,
                        });
                    }
                    PopupDecision::ControlledPopup => {
                        if let Ok(deferral) = args.GetDeferral() {
                            let req_id = POPUP_REQ_SEQ.fetch_add(1, Ordering::Relaxed);
                            let (width, height) = clamp_popup_size(req_w, req_h);
                            PENDING_POPUPS.with(|map| {
                                map.borrow_mut().insert(
                                    req_id,
                                    PendingPopupRequest {
                                        args: args.clone(),
                                        deferral,
                                    },
                                );
                            });
                            let _ = proxy.send_event(UserEvent::CreatePopupWindow {
                                req_id,
                                opener_id: tab_id,
                                url: uri,
                                private,
                                width,
                                height,
                            });
                        } else {
                            let _ = args.SetHandled(true);
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn attach_new_window_handler(
    _tab_id: u32,
    _private: bool,
    _webview: &WebView,
    _blocker: Arc<AdBlocker>,
    _adblock_enabled: Arc<AtomicBool>,
    _proxy: EventLoopProxy<UserEvent>,
) {
}

#[cfg(target_os = "windows")]
fn emit_download_update(
    op: &ICoreWebView2DownloadOperation,
    id: u64,
    proxy: &EventLoopProxy<UserEvent>,
) {
    unsafe {
        let mut bytes = 0i64;
        let _ = op.BytesReceived(&mut bytes);
        let mut total = 0i64;
        let _ = op.TotalBytesToReceive(&mut total);
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let _ = op.State(&mut state);
        let mut path_pw = PWSTR::null();
        let path = if op.ResultFilePath(&mut path_pw).is_ok() {
            take_pwstr(path_pw)
        } else {
            String::new()
        };
        let (status, error): (&'static str, String) =
            if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                ("completed", String::new())
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
                let _ = op.InterruptReason(&mut reason);
                if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                    ("cancelled", "Download canceled".to_string())
                } else {
                    let error = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
                    {
                        "Network error while downloading"
                    } else {
                        "Download failed"
                    };
                    ("failed", error.to_string())
                }
            } else {
                ("running", String::new())
            };
        let _ = proxy.send_event(UserEvent::DownloadUpdated {
            id,
            bytes_received: bytes,
            bytes_total: total,
            status,
            path,
            error,
        });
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
    storage: Arc<Mutex<Storage>>,
    proxy: EventLoopProxy<UserEvent>,
) {
    attach_accelerator_shortcuts(webview, proxy.clone(), false);

    let core = webview.webview();
    let env = webview.environment();

    unsafe {
        // 0. Sync HTML5 DOM Fullscreen (`element.requestFullscreen()` / YouTube fullscreen button)
        //    with Nuvora's native frameless window & chrome bar visibility.
        let p_fs = proxy.clone();
        let mut fs_token = 0i64;
        let _ = core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    let mut contains = BOOL(0);
                    if wv.ContainsFullScreenElement(&mut contains).is_ok() {
                        let _ = p_fs.send_event(UserEvent::HtmlFullscreen {
                            id: tab_id,
                            fullscreen: contains.as_bool(),
                        });
                    }
                }
                Ok(())
            })),
            &mut fs_token,
        );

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

        let p_block = proxy.clone();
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

        // 4. Track downloads (start, live progress, completion/failure/cancel, saved path)
        if let Ok(webview4) = core.cast::<ICoreWebView2_4>() {
            let p_dl = proxy;
            let st_dl = storage;
            let mut dl_token = 0i64;
            let _ = webview4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let Ok(op) = args.DownloadOperation() else {
                        return Ok(());
                    };
                    let mut uri_pw = PWSTR::null();
                    let url = if op.Uri(&mut uri_pw).is_ok() {
                        take_pwstr(uri_pw)
                    } else {
                        String::new()
                    };
                    let mut path_pw = PWSTR::null();
                    let mut path = if args.ResultFilePath(&mut path_pw).is_ok() {
                        take_pwstr(path_pw)
                    } else {
                        String::new()
                    };
                    let mut mime_pw = PWSTR::null();
                    let mime_type = if op.MimeType(&mut mime_pw).is_ok() {
                        take_pwstr(mime_pw)
                    } else {
                        String::new()
                    };
                    let mut total = 0i64;
                    let _ = op.TotalBytesToReceive(&mut total);
                    let mut file_name = Path::new(&path)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "download".to_string());

                    // Honor the user's download folder and avoid overwriting duplicate filenames.
                    let (configured, reserved_paths) = st_dl
                        .lock()
                        .ok()
                        .map(|g| {
                            let configured = g.load_settings().download_dir;
                            let reserved = g
                                .list_downloads()
                                .into_iter()
                                .filter(|d| d.status == "running" || d.status == "pending")
                                .filter(|d| !d.path.trim().is_empty())
                                .map(|d| PathBuf::from(d.path))
                                .collect::<Vec<_>>();
                            (configured, reserved)
                        })
                        .unwrap_or_default();
                    let default_parent = Path::new(&path)
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(PathBuf::from);
                    let preferred_parent = if configured.trim().is_empty() {
                        default_parent.clone()
                    } else {
                        let p = PathBuf::from(configured.trim());
                        p.is_absolute().then_some(p)
                    };
                    let target_parent = preferred_parent
                        .filter(|p| {
                            std::fs::create_dir_all(p).is_ok() && p.is_dir()
                        })
                        .or(default_parent)
                        .unwrap_or_else(crate::downloads::default_downloads_dir);
                    let target = crate::downloads::unique_download_path_avoiding(
                        &target_parent,
                        &file_name,
                        &reserved_paths,
                    );
                    let target_str = target.to_string_lossy().into_owned();
                    if target_str != path
                        && args
                            .SetResultFilePath(&HSTRING::from(target_str.as_str()))
                            .is_ok()
                    {
                        path = target_str;
                        if let Some(name) = Path::new(&path)
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                        {
                            file_name = name;
                        }
                    }

                    let id = DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
                    let _ = p_dl.send_event(UserEvent::DownloadStarted {
                        id,
                        url,
                        file_name,
                        mime_type,
                        bytes_total: total,
                        path,
                    });

                    let p_prog = p_dl.clone();
                    let _ = op.add_BytesReceivedChanged(
                        &BytesReceivedChangedEventHandler::create(Box::new(move |oper, _| {
                            if let Some(oper) = oper {
                                emit_download_update(&oper, id, &p_prog);
                            }
                            Ok(())
                        })),
                        &mut 0i64,
                    );
                    let p_state = p_dl.clone();
                    let _ = op.add_StateChanged(
                        &StateChangedEventHandler::create(Box::new(move |oper, _| {
                            if let Some(oper) = oper {
                                emit_download_update(&oper, id, &p_state);
                            }
                            Ok(())
                        })),
                        &mut 0i64,
                    );
                    // Suppress WebView2's own download flyout (edge://downloads); the app tracks it.
                    let _ = args.SetHandled(true);
                    Ok(())
                })),
                &mut dl_token,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn attach_chromium_hooks(
    _tab_id: u32,
    _webview: &WebView,
    _blocker: Arc<AdBlocker>,
    _adblock_enabled: Arc<AtomicBool>,
    _storage: Arc<Mutex<Storage>>,
    _proxy: EventLoopProxy<UserEvent>,
) {
}

pub fn open_devtools(webview: &WebView) {
    #[cfg(target_os = "windows")]
    unsafe {
        let _ = webview.webview().OpenDevToolsWindow();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = webview;
}

pub fn exit_dom_fullscreen(webview: &WebView) {
    let _ = webview.evaluate_script(
        "if(document.fullscreenElement){try{document.exitFullscreen();}catch(_){}}",
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_function_and_devtools_shortcuts_with_repeat_guard() {
        assert_eq!(map_win32_shortcut(0x7A, false, false, false, false, false), Some(Some("fullscreen")));
        assert_eq!(map_win32_shortcut(0x7A, false, false, false, true, false), Some(None));
        assert_eq!(map_win32_shortcut(0x7B, false, false, false, false, false), Some(Some("devtools")));
        assert_eq!(map_win32_shortcut(0x49, true, true, false, false, false), Some(Some("devtools")));
        assert_eq!(map_win32_shortcut(0x74, false, false, false, false, false), Some(Some("reload")));
        assert_eq!(map_win32_shortcut(0x75, false, false, false, false, false), Some(Some("focus_url")));
    }

    #[test]
    fn maps_tab_and_navigation_accelerators_without_blocking_editing_or_find() {
        assert_eq!(map_win32_shortcut(0x54, true, false, false, false, false), Some(Some("new")));
        assert_eq!(map_win32_shortcut(0x54, true, true, false, false, false), Some(Some("reopen")));
        assert_eq!(map_win32_shortcut(0x57, true, false, false, false, false), Some(Some("key_close")));
        assert_eq!(map_win32_shortcut(0x09, true, false, false, true, false), Some(Some("tab:next")));
        assert_eq!(map_win32_shortcut(0x09, true, true, false, true, false), Some(Some("tab:prev")));
        assert_eq!(map_win32_shortcut(0x25, false, false, true, false, false), Some(Some("back")));
        assert_eq!(map_win32_shortcut(0xBB, true, false, false, true, false), Some(Some("zoom:in")));
        // Must leave Ctrl+C, Ctrl+V, Ctrl+F, and AltGr (Ctrl+Alt) unhandled for native Chromium behavior
        assert_eq!(map_win32_shortcut(0x43, true, false, false, false, false), None);
        assert_eq!(map_win32_shortcut(0x56, true, false, false, false, false), None);
        assert_eq!(map_win32_shortcut(0x46, true, false, false, false, false), None);
        assert_eq!(map_win32_shortcut(0x44, true, false, true, false, false), None);
    }

    #[test]
    fn classifies_oauth_and_popup_requests_safely() {
        // Non-user-initiated popups are always denied
        assert_eq!(
            classify_popup_request("https://accounts.google.com/o/oauth2/v2/auth", false, true, true, false),
            PopupDecision::Deny
        );
        // Google OAuth with user gesture opens controlled popup preserving window.opener
        assert_eq!(
            classify_popup_request("https://accounts.google.com/o/oauth2/v2/auth?client_id=1", true, false, true, false),
            PopupDecision::ControlledPopup
        );
        // Empty / about:blank window.open() with user gesture opens controlled popup
        assert_eq!(
            classify_popup_request("", true, true, false, false),
            PopupDecision::ControlledPopup
        );
        assert_eq!(
            classify_popup_request("about:blank", true, false, false, false),
            PopupDecision::ControlledPopup
        );
        // Explicit size window.open() opens controlled popup
        assert_eq!(
            classify_popup_request("https://example.com/auth", true, true, true, false),
            PopupDecision::ControlledPopup
        );
        // Standard target="_blank" link opens in a new tab
        assert_eq!(
            classify_popup_request("https://example.com/article", true, false, true, false),
            PopupDecision::NewTab
        );
        // Disallowed/privileged or adblocked URLs are denied
        assert_eq!(
            classify_popup_request("http://brows.internal/settings", true, true, false, false),
            PopupDecision::Deny
        );
        assert_eq!(
            classify_popup_request("javascript:alert(1)", true, true, false, false),
            PopupDecision::Deny
        );
        assert_eq!(
            classify_popup_request("https://ads.example/pop", true, true, true, true),
            PopupDecision::Deny
        );
    }

    #[test]
    fn clamps_popup_dimensions_to_usable_bounds() {
        assert_eq!(clamp_popup_size(0, 0), (520.0, 680.0));
        assert_eq!(clamp_popup_size(100, 100), (400.0, 460.0));
        assert_eq!(clamp_popup_size(5000, 5000), (1280.0, 920.0));
        assert_eq!(clamp_popup_size(500, 640), (500.0, 640.0));
    }
}
