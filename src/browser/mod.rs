//! Browser shell: frameless tao window, React + TypeScript UI surfaces,
//! and multi-tab Chromium (WebView2) content engine.
mod engine;
mod importer;
mod ipc;
mod omnibox;
mod suggest;
mod tabs;

use crate::{
    adblock::{shield_script, AdBlocker},
    downloads,
    privacy,
    storage::{AppSettings, DownloadRecord, Storage},
};
use ipc::{parse_ipc_message, UiCommand};
use omnibox::{BOOKMARKS_URL, DOWNLOADS_URL, HISTORY_URL, HOME, SETTINGS_URL};
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tabs::Tab;
use tao::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    keyboard::KeyCode,
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, ResizeDirection, Window, WindowBuilder},
};
use suggest::{SuggestCache, SuggestionItem};
use wry::{dpi, NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder};

const TAB_ROW_H: f64 = 38.0;
const NAV_BAR_H: f64 = 40.0;
const BM_BAR_H: f64 = 28.0;
const VTABS_W: f64 = 205.0;
const MENU_W: f64 = 284.0;
const MENU_EXPANDED_W: f64 = 576.0;
const MENU_H: f64 = 382.0;
const DARK_BG: (u8, u8, u8, u8) = (16, 17, 21, 255);

pub enum UserEvent {
    Ipc(String),
    Title(u32, String),
    Loading(u32, bool, String),
    RevealTab(u32),
    HistoryState { id: u32, can_go_back: bool, can_go_forward: bool },
    HtmlFullscreen { id: u32, fullscreen: bool },
    EscapeKey,
    LiveSuggestionsReady(String),
    Navigate(u32, String),
    OpenPopupTab { opener_id: u32, url: String, private: bool, trusted: bool },
    CreatePopupWindow { req_id: u64, opener_id: u32, url: String, private: bool, width: f64, height: f64 },
    ClosePopupWindow { popup_id: u32 },
    PopupTitle { popup_id: u32, title: String },
    OpenExternalTab { replace_id: u32, url: String, private: bool },
    CosmeticDomScan { id: u32, url: String, classes: Vec<String>, ids: Vec<String> },
    TrackerBlocked,
    DownloadStarted {
        id: u64,
        url: String,
        file_name: String,
        mime_type: String,
        bytes_total: i64,
        path: String,
    },
    DownloadUpdated {
        id: u64,
        bytes_received: i64,
        bytes_total: i64,
        status: &'static str,
        path: String,
        error: String,
    },
    DownloadsChanged,
    HideDownloadToastIfMatch(u64),
    RetryDownload { id: i64 },
    StartDownloadDrag { id: i64 },
    PruneRetryContexts,
    SettingsChanged,
    Exit,
}

#[derive(Clone)]
struct EventSink(Arc<dyn Fn(UserEvent) + Send + Sync>);

impl EventSink {
    fn from_proxy(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self(Arc::new(move |event| {
            let _ = proxy.send_event(event);
        }))
    }

    fn send_event(&self, event: UserEvent) -> Result<(), ()> {
        (self.0)(event);
        Ok(())
    }
}

const INTERNAL_UI_ORIGIN: &str = "http://brows.internal";
const INTERNAL_UI_HOST: &str = "brows.internal";
const API_TOKEN_HEADER: &str = "x-nuvora-api-token";
const TRUSTED_INTERNAL_PATHS: &[&str] = &[
    "/",
    "/newtab",
    "/settings",
    "/history",
    "/bookmarks",
    "/downloads",
    "/downloads-popup",
    "/chrome",
    "/vtabs",
    "/menu",
    "/omnibox",
];

fn parse_origin(raw: &str, strict_header: bool) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || (strict_header && trimmed != raw) {
        return None;
    }
    let u = url::Url::parse(trimmed).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    if strict_header && (u.query().is_some() || u.fragment().is_some() || u.path() != "/") {
        return None;
    }
    Some(u.origin().ascii_serialization())
}

fn dev_origin_from_env() -> Option<String> {
    std::env::var("NUVORA_DEV_URL")
        .ok()
        .and_then(|raw| parse_origin(&raw, true))
}

fn is_trusted_internal_path(path: &str) -> bool {
    TRUSTED_INTERNAL_PATHS.contains(&path)
}

fn is_trusted_internal_url(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else {
        return false;
    };
    u.scheme() == "http"
        && u.host_str() == Some(INTERNAL_UI_HOST)
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && is_trusted_internal_path(u.path())
}

fn is_privileged_protocol_url(raw: &str) -> bool {
    if omnibox::is_internal(raw) {
        return true;
    }
    let Ok(u) = url::Url::parse(raw) else {
        return false;
    };
    matches!(u.scheme(), "brows" | "nuvora" | "chrome")
        || (matches!(u.scheme(), "http" | "https")
            && u.host_str()
                .map(|h| h == INTERNAL_UI_HOST || h.starts_with("brows."))
                .unwrap_or(false))
}

fn parse_safe_http_url(raw: &str) -> Option<url::Url> {
    if raw.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let u = url::Url::parse(raw).ok()?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return None;
    }
    // Reject explicit empty userinfo (e.g. https://@host) as malformed.
    let scheme_end = raw.find("://")? + 3;
    let rest = raw.get(scheme_end..)?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if rest[..authority_end].contains('@') {
        return None;
    }
    Some(u)
}

fn same_retry_target(a: &str, b: &str) -> bool {
    match (parse_safe_http_url(a), parse_safe_http_url(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[derive(Default)]
struct RetryRegistry {
    reservations: Vec<(String, Instant)>,
    contexts: Vec<String>,
}

static RETRY_REGISTRY: Mutex<RetryRegistry> = Mutex::new(RetryRegistry {
    reservations: Vec::new(),
    contexts: Vec::new(),
});

const RETRY_RESERVATION_TTL: Duration = Duration::from_secs(35);

/// Atomically reserves a retry slot for `url`. Returns false when a retry for the same
/// target is already reserved or has a live retry context (including redirected downloads,
/// whose history row URL differs from the original but whose context keeps the original).
fn reserve_retry(url: &str) -> bool {
    let Ok(mut r) = RETRY_REGISTRY.lock() else { return false };
    r.reservations.retain(|(_, t)| t.elapsed() < RETRY_RESERVATION_TTL);
    if r.reservations.iter().any(|(u, _)| same_retry_target(u, url))
        || r.contexts.iter().any(|u| same_retry_target(u, url))
    {
        return false;
    }
    r.reservations.push((url.to_string(), Instant::now()));
    true
}

fn release_retry_reservation(url: &str) {
    if let Ok(mut r) = RETRY_REGISTRY.lock() {
        r.reservations.retain(|(u, _)| !same_retry_target(u, url));
    }
}

fn set_retry_contexts(urls: Vec<String>) {
    if let Ok(mut r) = RETRY_REGISTRY.lock() {
        r.contexts = urls;
    }
}

fn retry_attempt_matches(context_url: &str, previous_url: Option<&str>, incoming_url: &str) -> bool {
    same_retry_target(context_url, incoming_url)
        || previous_url.map_or(false, |u| same_retry_target(u, incoming_url))
}

fn is_allowed_content_navigation(raw: &str) -> bool {
    parse_safe_http_url(raw).is_some() && !is_privileged_protocol_url(raw)
}

fn is_allowed_ui_surface_navigation(raw: &str, auth: &ApiAuth) -> bool {
    let Ok(u) = url::Url::parse(raw) else {
        return false;
    };
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let origin = u.origin().ascii_serialization();
    if !auth.is_trusted_origin(&origin) {
        return false;
    }
    if origin == INTERNAL_UI_ORIGIN {
        is_trusted_internal_path(u.path())
    } else {
        matches!(u.scheme(), "http" | "https")
    }
}

fn random_hex(byte_len: usize) -> Result<String, getrandom::Error> {
    let mut bytes = vec![0u8; byte_len];
    getrandom::getrandom(&mut bytes)?;
    let mut out = String::with_capacity(byte_len * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn generate_secret(prefix: &str) -> Result<String, getrandom::Error> {
    random_hex(32).map(|hex| format!("{prefix}{hex}"))
}

fn generate_api_token() -> Result<String, getrandom::Error> {
    generate_secret("nv_api_")
}

fn generate_ipc_secret() -> Result<String, getrandom::Error> {
    generate_secret("nv_")
}

fn build_ui_token_script(token: &str, auth: &ApiAuth) -> String {
    let token_json = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".to_string());
    let origins_json =
        serde_json::to_string(&auth.trusted_origins).unwrap_or_else(|_| "[]".to_string());
    format!(
        "(function(){{var allowed={origins_json};if(window.top!==window)return;if(allowed.indexOf(window.location.origin)===-1)return;window.__NUVORA_API_TOKEN={token_json};}})();"
    )
}

fn internal_html_csp(nonce: Option<&str>) -> String {
    let script_src = match nonce {
        Some(nonce) => format!("'self' 'nonce-{nonce}'"),
        None => "'self'".to_string(),
    };
    format!(
        "default-src 'self'; script-src {script_src}; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https: http:; connect-src 'self'; font-src 'self' data:; media-src 'self' blob: https:; object-src 'none'; base-uri 'none'; frame-ancestors 'self'; frame-src 'none'; form-action 'self'"
    )
}

struct ApiAuth {
    token: String,
    trusted_origins: Vec<String>,
}

impl ApiAuth {
    fn new(token: &str, dev_origin: Option<String>) -> Self {
        let mut trusted_origins = vec![INTERNAL_UI_ORIGIN.to_string()];
        if let Some(origin) = dev_origin {
            if !trusted_origins.contains(&origin) {
                trusted_origins.push(origin);
            }
        }
        Self {
            token: token.to_string(),
            trusted_origins,
        }
    }

    fn token_matches(&self, req: &wry::http::Request<Vec<u8>>) -> bool {
        let mut values = req.headers().get_all(API_TOKEN_HEADER).iter();
        let Some(value) = values.next() else {
            return false;
        };
        if values.next().is_some() {
            return false;
        }
        let Ok(raw) = value.to_str() else {
            return false;
        };
        constant_time_eq(raw.as_bytes(), self.token.as_bytes())
    }

    fn origin_from_request(&self, req: &wry::http::Request<Vec<u8>>) -> Result<Option<String>, ()> {
        let mut values = req.headers().get_all("origin").iter();
        let Some(value) = values.next() else {
            return Ok(None);
        };
        if values.next().is_some() {
            return Err(());
        }
        let raw = value.to_str().map_err(|_| ())?;
        let origin = parse_origin(raw, true).ok_or(())?;
        Ok(Some(origin))
    }

    fn is_trusted_origin(&self, origin: &str) -> bool {
        self.trusted_origins.iter().any(|allowed| allowed == origin)
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

type ProtocolResponse = wry::http::Response<Cow<'static, [u8]>>;

fn api_error_response(status: wry::http::StatusCode, error: &str) -> ProtocolResponse {
    wry::http::Response::builder()
        .status(status)
        .header("Content-Type", "application/json")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Owned(
            json!({"ok": false, "error": error}).to_string().into_bytes(),
        ))
        .unwrap()
}

fn api_preflight_response(origin: &str) -> ProtocolResponse {
    wry::http::Response::builder()
        .status(204)
        .header("Access-Control-Allow-Origin", origin)
        .header("Access-Control-Allow-Methods", "GET, POST")
        .header("Access-Control-Allow-Headers", "Content-Type, X-Nuvora-Api-Token")
        .header("Access-Control-Max-Age", "600")
        .header("Vary", "Origin")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Borrowed(&[][..]))
        .unwrap()
}

fn index_html_with_token(token: &str, nonce: &str) -> Cow<'static, [u8]> {
    let token_json = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!(
        "<script nonce=\"{nonce}\">window.__NUVORA_API_TOKEN={token_json};</script>"
    );
    let html = include_str!("../../frontend/dist/index.html");
    let body = match html.find("<head>") {
        Some(idx) => {
            let split = idx + "<head>".len();
            format!("{}{}{}", &html[..split], script, &html[split..])
        }
        None => format!("{script}{html}"),
    };
    Cow::Owned(body.into_bytes())
}

fn index_html_without_token() -> Cow<'static, [u8]> {
    Cow::Borrowed(include_str!("../../frontend/dist/index.html").as_bytes())
}

fn internal_html_response(body: Cow<'static, [u8]>, csp: String) -> ProtocolResponse {
    wry::http::Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Cache-Control", "no-store")
        .header("Pragma", "no-cache")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "SAMEORIGIN")
        .header("Referrer-Policy", "no-referrer")
        .header("Content-Security-Policy", csp)
        .body(body)
        .unwrap()
}

fn not_found_response() -> ProtocolResponse {
    wry::http::Response::builder()
        .status(wry::http::StatusCode::NOT_FOUND)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Borrowed(b"Not found".as_slice()))
        .unwrap()
}

fn static_asset_response(path: &str) -> Option<ProtocolResponse> {
    let (mime, body): (&str, &'static [u8]) = match path {
        "/assets/app.js" => (
            "application/javascript; charset=utf-8",
            include_bytes!("../../frontend/dist/assets/app.js"),
        ),
        "/assets/app.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../../frontend/dist/assets/app.css"),
        ),
        "/logo.png" => ("image/png", include_bytes!("../../ui/logo.png")),
        "/wallpapers/dunes.jpg" => (
            "image/jpeg",
            include_bytes!("../../ui/wallpapers/dunes.jpg"),
        ),
        "/wallpapers/alps.jpg" => (
            "image/jpeg",
            include_bytes!("../../ui/wallpapers/alps.jpg"),
        ),
        "/wallpapers/ocean.jpg" => (
            "image/jpeg",
            include_bytes!("../../ui/wallpapers/ocean.jpg"),
        ),
        "/wallpapers/city.jpg" => (
            "image/jpeg",
            include_bytes!("../../ui/wallpapers/city.jpg"),
        ),
        _ => return None,
    };
    Some(
        wry::http::Response::builder()
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff")
            .body(Cow::Borrowed(body))
            .unwrap(),
    )
}

fn download_to_json(d: &DownloadRecord) -> serde_json::Value {
    let path = Path::new(&d.path);
    let active = matches!(d.status.as_str(), "running" | "pending");
    let file_exists = !active && !d.path.trim().is_empty() && path.is_file();
    let can_show_in_folder = !d.path.trim().is_empty()
        && (path.exists()
            || path
                .parent()
                .map(|p| !p.as_os_str().is_empty() && p.exists())
                .unwrap_or(false));
    let retryable = matches!(d.status.as_str(), "failed" | "cancelled" | "interrupted")
        && parse_safe_http_url(&d.url).is_some();
    json!({
        "id": d.id,
        "system_download_id": d.id,
        "url": d.url,
        "file_name": d.file_name,
        "mime_type": d.mime_type,
        "status": d.status,
        "bytes_downloaded": d.bytes_downloaded.max(0),
        "bytes_total": d.bytes_total.max(0),
        "error": if d.error.is_empty() { serde_json::Value::Null } else { json!(d.error) },
        "created_at": d.created_at,
        "completed_at": d.completed_at,
        "path": d.path,
        "checksum": d.checksum,
        "file_exists": file_exists,
        "can_open": file_exists,
        "can_show_in_folder": can_show_in_folder,
        "can_retry": retryable,
        "requires_confirmation": file_exists && downloads::is_executable_file(path),
    })
}

struct SmokeState {
    data_dir: std::path::PathBuf,
    ui_ready: bool,
    tab_loaded: bool,
    completed: bool,
}

struct RetryContext {
    url: String,
    download_id: Option<u64>,
    created_at: Instant,
    _webview: WebView,
}

struct PopupWindow {
    id: u32,
    window: Window,
    _webview: WebView,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DownloadPopupMode {
    Hidden,
    Click,
    Toast,
}

impl DownloadPopupMode {
    fn as_str(self) -> &'static str {
        match self {
            DownloadPopupMode::Hidden => "hidden",
            DownloadPopupMode::Click => "click",
            DownloadPopupMode::Toast => "toast",
        }
    }
}

struct Browser {
    window: Window,
    chrome: WebView,
    vtabs: WebView,
    menu_win: Window,
    menu_wv: WebView,
    menu_open: bool,
    menu_opened_at: Instant,
    omni_win: Window,
    omni_wv: WebView,
    omni_open: bool,
    omni_query: String,
    omni_anchor: (f64, f64, f64),
    omni_items: Vec<SuggestionItem>,
    omni_selected: i32,
    dl_win: Window,
    dl_wv: WebView,
    dl_mode: DownloadPopupMode,
    dl_anchor: (f64, f64),
    dl_anchor_set: bool,
    dl_gen: u64,
    dl_opened_at: Instant,
    dl_closed_at: Instant,
    dl_dragging: bool,
    dl_toast_ids: Vec<i64>,
    suggest_cache: Arc<SuggestCache>,
    ipc_secret: String,
    api_auth: Arc<ApiAuth>,
    last_layout: Cell<(u32, u32, u32, u32)>,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Vec<Tab>,
    retired_tabs: Vec<Tab>,
    popups: Vec<PopupWindow>,
    next_popup_id: u32,
    preclosed_tab: Option<u32>,
    closed_tabs: Vec<String>,
    active: usize,
    next_id: u32,
    blocker: Arc<AdBlocker>,
    adblock_enabled: Arc<AtomicBool>,
    unsaved_blocks: u64,
    storage: Arc<Mutex<Storage>>,
    active_downloads: HashMap<u64, i64>,
    retry_contexts: Vec<RetryContext>,
    download_ui_at: Instant,
    settings: AppSettings,
    f11_fullscreen: bool,
    html_fullscreen_tab: Option<u32>,
    smoke: Option<SmokeState>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: dpi::LogicalPosition::new(x, y).into(),
        size: dpi::LogicalSize::new(w.max(0.0), h.max(0.0)).into(),
    }
}

fn logical_size(w: &Window) -> (f64, f64) {
    let s = w.inner_size().to_logical::<f64>(w.scale_factor());
    (s.width, s.height)
}

fn ui_surface_url(surface: &str) -> String {
    if let Ok(dev) = std::env::var("NUVORA_DEV_URL") {
        let base = dev.trim_end_matches('/');
        if !base.is_empty() {
            return format!("{base}/?surface={surface}");
        }
    }
    format!("http://brows.internal/{surface}?surface={surface}")
}

fn configure_noactivate_popup(win: &Window) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        };
        let hwnd = HWND(win.hwnd() as _);
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            cur | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize),
        );
    }
}

fn set_noactivate_popup_visible(win: &Window, visible: bool) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};
        let hwnd = HWND(win.hwnd() as _);
        let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    #[cfg(not(target_os = "windows"))]
    win.set_visible(visible);
}

fn set_popup_activatable(win: &Window, activatable: bool) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        };
        let hwnd = HWND(win.hwnd() as _);
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if activatable {
            (cur & !(WS_EX_NOACTIVATE.0 as isize)) | (WS_EX_TOOLWINDOW.0 as isize)
        } else {
            cur | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize)
        };
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (win, activatable);
}

#[derive(Deserialize)]
struct DomScanMsg {
    id: u32,
    url: String,
    #[serde(default)]
    c: Vec<String>,
    #[serde(default)]
    i: Vec<String>,
}

fn parse_download_id(body: &[u8]) -> Option<i64> {
    parse_download_request(body).map(|(id, _)| id)
}

fn parse_download_request(body: &[u8]) -> Option<(i64, bool)> {
    #[derive(Deserialize)]
    struct IdIn {
        id: i64,
        #[serde(default)]
        confirm: bool,
    }
    if let Ok(v) = serde_json::from_slice::<IdIn>(body) {
        return (v.id > 0).then_some((v.id, v.confirm));
    }
    std::str::from_utf8(body)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .map(|id| (id, false))
}

fn download_location_json(storage: &Arc<Mutex<Storage>>) -> serde_json::Value {
    let configured = storage
        .lock()
        .map(|g| g.load_settings().download_dir)
        .unwrap_or_default();
    let default_path = downloads::default_downloads_dir().to_string_lossy().into_owned();
    let using_default = configured.trim().is_empty();
    let path = if using_default {
        default_path.clone()
    } else {
        configured
    };
    json!({
        "path": path,
        "default_path": default_path,
        "using_default": using_default,
    })
}

fn privacy_clean_url(storage: &Arc<Mutex<Storage>>, raw_url: &str) -> String {
    let (do_strip, do_https) = storage
        .lock()
        .map(|g| {
            let s = g.load_settings();
            (s.strip_tracking, s.https_upgrade)
        })
        .unwrap_or((true, true));
    let mut clean = raw_url.to_string();
    if do_strip {
        clean = privacy::sanitize(&clean);
    }
    if do_https {
        clean = privacy::upgrade_https(&clean);
    }
    if clean != raw_url {
        if let Ok(g) = storage.lock() {
            let mut s = g.load_settings();
            s.trackers_blocked += 1;
            let _ = g.save_settings(&s);
        }
    }
    clean
}

fn build_trusted_ui_protocol_response(
    req: wry::http::Request<Vec<u8>>,
    storage: &Arc<Mutex<Storage>>,
    suggest_cache: &Arc<SuggestCache>,
    proxy: &EventSink,
    auth: &ApiAuth,
) -> ProtocolResponse {
    let path = req.uri().path();
    let method = req.method().as_str();
    let is_api = path == "/api" || path.starts_with("/api/");
    let mut cors_origin = None;

    if is_api {
        let request_origin = auth.origin_from_request(&req);
        if method == "OPTIONS" {
            return match request_origin {
                Ok(Some(origin)) if auth.is_trusted_origin(&origin) => {
                    api_preflight_response(&origin)
                }
                _ => api_error_response(
                    wry::http::StatusCode::FORBIDDEN,
                    "Untrusted or missing origin.",
                ),
            };
        }
        if !auth.token_matches(&req) {
            return api_error_response(
                wry::http::StatusCode::UNAUTHORIZED,
                "Missing or invalid API token.",
            );
        }
        let state_changing = method != "GET" && method != "HEAD";
        match request_origin {
            Ok(Some(origin)) if auth.is_trusted_origin(&origin) => cors_origin = Some(origin),
            Ok(Some(_)) => {
                return api_error_response(
                    wry::http::StatusCode::FORBIDDEN,
                    "Untrusted request origin.",
                );
            }
            Err(()) => {
                return api_error_response(
                    wry::http::StatusCode::FORBIDDEN,
                    "Malformed request origin.",
                );
            }
            Ok(None) if state_changing => {
                return api_error_response(
                    wry::http::StatusCode::FORBIDDEN,
                    "Missing request origin.",
                );
            }
            Ok(None) => {}
        }
    }

    if !is_api {
        if let Some(resp) = static_asset_response(path) {
            return resp;
        }
    }

    let resp = |mime: &str, body: Cow<'static, [u8]>| {
        let mut builder = wry::http::Response::builder()
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff");
        if is_api {
            builder = builder.header("Cache-Control", "no-store");
        }
        if let Some(origin) = cors_origin.as_deref() {
            builder = builder
                .header("Access-Control-Allow-Origin", origin)
                .header("Vary", "Origin");
        }
        builder.body(body).unwrap()
    };
    let json_resp = |val: serde_json::Value| resp("application/json", Cow::Owned(val.to_string().into_bytes()));

    match (method, path) {
        ("GET", "/api/settings") => {
            let s = storage.lock().map(|g| g.load_settings()).unwrap_or_default();
            json_resp(serde_json::to_value(s).unwrap_or_default())
        }
        ("POST", "/api/settings") => {
            if let Ok(mut incoming) = serde_json::from_slice::<AppSettings>(req.body()) {
                if let Ok(g) = storage.lock() {
                    incoming.trackers_blocked = g.load_settings().trackers_blocked;
                    let _ = g.save_settings(&incoming);
                }
                let _ = proxy.send_event(UserEvent::SettingsChanged);
            }
            json_resp(json!({"ok": true}))
        }
        ("GET", "/api/history") => {
            let list = storage.lock().map(|g| g.list_history(200)).unwrap_or_default();
            json_resp(serde_json::to_value(list).unwrap_or_default())
        }
        ("POST", "/api/history/delete") => {
            if let Ok(id) = std::str::from_utf8(req.body()).unwrap_or("").trim().parse::<i64>() {
                if let Ok(g) = storage.lock() {
                    g.delete_history(id);
                }
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/history/clear") => {
            if let Ok(g) = storage.lock() {
                g.clear_history();
            }
            json_resp(json!({"ok": true}))
        }
        ("GET", "/api/bookmarks") => {
            let list = storage.lock().map(|g| g.list_bookmarks()).unwrap_or_default();
            json_resp(serde_json::to_value(list).unwrap_or_default())
        }
        ("POST", "/api/bookmarks/add") => {
            #[derive(Deserialize)]
            struct BmIn {
                url: String,
                title: String,
            }
            if let Ok(b) = serde_json::from_slice::<BmIn>(req.body()) {
                if let Ok(g) = storage.lock() {
                    if !g.is_bookmarked(&b.url) {
                        g.toggle_bookmark(&b.url, &b.title);
                    }
                }
                let _ = proxy.send_event(UserEvent::SettingsChanged);
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/bookmarks/delete") => {
            if let Ok(id) = std::str::from_utf8(req.body()).unwrap_or("").trim().parse::<i64>() {
                if let Ok(g) = storage.lock() {
                    g.delete_bookmark(id);
                }
                let _ = proxy.send_event(UserEvent::SettingsChanged);
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/bookmarks/update") => {
            #[derive(Deserialize)]
            struct BmUpd {
                id: i64,
                title: String,
                url: String,
            }
            if let Ok(b) = serde_json::from_slice::<BmUpd>(req.body()) {
                if let Ok(g) = storage.lock() {
                    g.update_bookmark(b.id, &b.title, &b.url);
                }
                let _ = proxy.send_event(UserEvent::SettingsChanged);
            }
            json_resp(json!({"ok": true}))
        }
        ("GET", "/api/suggest") => {
            let raw_q = req
                .uri()
                .query()
                .and_then(|qs| {
                    url::form_urlencoded::parse(qs.as_bytes())
                        .find(|(k, _)| k == "q")
                        .map(|(_, v)| v.into_owned())
                })
                .unwrap_or_default();
            let (items, engine) = storage
                .lock()
                .map(|g| {
                    let cfg = g.load_settings();
                    let eng = cfg.search_engine.clone();
                    let list = suggest::build_suggestions(&raw_q, &cfg, &g, suggest_cache);
                    (list, eng)
                })
                .unwrap_or_else(|_| (Vec::new(), "google".to_string()));
            let p_live = proxy.clone();
            suggest_cache.spawn_live_fetch(&raw_q, &engine, move |ready_q| {
                let _ = p_live.send_event(UserEvent::LiveSuggestionsReady(ready_q));
            });
            json_resp(serde_json::to_value(items).unwrap_or_default())
        }
        ("GET", "/api/import/detect") => {
            let browsers = importer::detect_installed_browsers();
            json_resp(serde_json::to_value(browsers).unwrap_or_default())
        }
        ("POST", "/api/import/run") => {
            let res = match serde_json::from_slice::<importer::ImportRequest>(req.body()) {
                Ok(payload) => match storage.lock() {
                    Ok(g) => {
                        let out = importer::import_from_detected_browser(
                            &payload.browser_id,
                            payload.import_history,
                            &g,
                        );
                        if let Ok(ref ok_res) = out {
                            if ok_res.bookmarks_imported > 0 {
                                let mut cfg = g.load_settings();
                                if cfg.bookmarks_bar == "never" {
                                    cfg.bookmarks_bar = "always".to_string();
                                    let _ = g.save_settings(&cfg);
                                }
                            }
                        }
                        out
                    }
                    Err(_) => Err("Failed to access storage database.".to_string()),
                },
                Err(e) => Err(format!("Invalid import request: {e}")),
            };
            let _ = proxy.send_event(UserEvent::SettingsChanged);
            match res {
                Ok(r) => json_resp(serde_json::to_value(r).unwrap_or_default()),
                Err(err) => json_resp(json!({"ok": false, "error": err})),
            }
        }
        ("POST", "/api/import/html") => {
            let html = std::str::from_utf8(req.body()).unwrap_or("");
            let res = storage
                .lock()
                .map(|g| {
                    let out = importer::import_from_html_string(html, &g);
                    if out.bookmarks_imported > 0 {
                        let mut cfg = g.load_settings();
                        if cfg.bookmarks_bar == "never" {
                            cfg.bookmarks_bar = "always".to_string();
                            let _ = g.save_settings(&cfg);
                        }
                    }
                    out
                })
                .ok();
            let _ = proxy.send_event(UserEvent::SettingsChanged);
            match res {
                Some(r) => json_resp(serde_json::to_value(r).unwrap_or_default()),
                None => json_resp(json!({"ok": false, "error": "Storage unavailable"})),
            }
        }
        ("POST", "/api/system/default-browser") => {
            match importer::register_and_open_default_browser_settings() {
                Ok(()) => json_resp(json!({"ok": true})),
                Err(err) => json_resp(json!({"ok": false, "error": err})),
            }
        }
        ("GET", "/api/downloads") => {
            let list: Vec<_> = storage
                .lock()
                .map(|g| {
                    g.reconcile_download_files();
                    g.list_downloads().iter().map(download_to_json).collect()
                })
                .unwrap_or_default();
            json_resp(json!(list))
        }
        ("GET", "/api/downloads/location") => json_resp(download_location_json(storage)),
        ("POST", "/api/downloads/location") => {
            #[derive(Deserialize)]
            struct LocationIn {
                #[serde(default)]
                path: String,
            }
            let Ok(payload) = serde_json::from_slice::<LocationIn>(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download location request."}));
            };
            let trimmed = payload.path.trim();
            if !trimmed.is_empty() {
                let dir = Path::new(trimmed);
                if !dir.is_absolute() {
                    return json_resp(json!({"ok": false, "error": "Download folder must be an absolute path."}));
                }
                if let Err(e) = std::fs::create_dir_all(dir) {
                    return json_resp(json!({"ok": false, "error": format!("Could not create folder: {e}")}));
                }
                if !dir.is_dir() {
                    return json_resp(json!({"ok": false, "error": "Download location is not a folder."}));
                }
            }
            if let Ok(g) = storage.lock() {
                let mut cfg = g.load_settings();
                cfg.download_dir = if trimmed.is_empty() { String::new() } else { trimmed.to_string() };
                let _ = g.save_settings(&cfg);
            }
            let _ = proxy.send_event(UserEvent::SettingsChanged);
            let mut value = download_location_json(storage);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("ok".into(), json!(true));
            }
            json_resp(value)
        }
        ("POST", "/api/downloads/clear") => {
            let removed = storage
                .lock()
                .map(|g| g.clear_finished_downloads())
                .unwrap_or(0);
            let _ = proxy.send_event(UserEvent::DownloadsChanged);
            json_resp(json!({"ok": true, "removed": removed}))
        }
        ("POST", "/api/downloads/remove") => {
            let Some(id) = parse_download_id(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            if matches!(record.status.as_str(), "running" | "pending") {
                return json_resp(json!({"ok": false, "error": "Cannot remove an active download from history."}));
            }
            let removed = storage.lock().map(|g| g.delete_download(id)).unwrap_or(false);
            if removed {
                let _ = proxy.send_event(UserEvent::DownloadsChanged);
            }
            json_resp(json!({"ok": removed, "error": if removed { serde_json::Value::Null } else { json!("Download not found.") }}))
        }
        ("GET", "/api/update/check") => {
            let res = crate::updater::check_latest_release(env!("CARGO_PKG_VERSION"));
            json_resp(serde_json::to_value(res).unwrap_or_default())
        }
        ("POST", "/api/update/install") => {
            #[derive(Deserialize)]
            struct InstallIn {
                url: String,
                #[serde(default)]
                asset_name: String,
            }
            let Ok(payload) = serde_json::from_slice::<InstallIn>(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid update request."}));
            };
            let asset_name = if payload.asset_name.trim().is_empty() {
                "Nuvora-Setup-x64.exe"
            } else {
                payload.asset_name.trim()
            };
            match crate::updater::download_and_launch_installer(&payload.url, asset_name) {
                Ok(_) => json_resp(json!({"ok": true})),
                Err(error) => json_resp(json!({"ok": false, "error": error})),
            }
        }
        ("GET", "/api/downloads/icon") => {
            let id = req
                .uri()
                .query()
                .and_then(|q| {
                    q.split('&').find_map(|pair| {
                        let (k, v) = pair.split_once('=')?;
                        (k == "id").then(|| v.parse::<i64>().ok()).flatten()
                    })
                })
                .filter(|id| *id > 0);
            let Some(id) = id else {
                return api_error_response(wry::http::StatusCode::BAD_REQUEST, "Invalid download id.");
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return api_error_response(wry::http::StatusCode::NOT_FOUND, "Download not found.");
            };
            if matches!(record.status.as_str(), "running" | "pending") || record.path.trim().is_empty() {
                return api_error_response(wry::http::StatusCode::NOT_FOUND, "File icon unavailable.");
            }
            let path = Path::new(&record.path);
            let Some(bmp) = downloads::extract_file_visual_bmp(path, 64) else {
                return api_error_response(wry::http::StatusCode::NOT_FOUND, "Could not extract file icon.");
            };
            let mut builder = wry::http::Response::builder()
                .status(200)
                .header("Content-Type", "image/bmp")
                .header("Cache-Control", "private, max-age=300")
                .header("X-Content-Type-Options", "nosniff");
            if let Some(origin) = cors_origin.as_deref() {
                builder = builder
                    .header("Access-Control-Allow-Origin", origin)
                    .header("Vary", "Origin");
            }
            builder.body(Cow::Owned(bmp)).unwrap()
        }
        ("POST", "/api/downloads/open-file") => {
            let Some((id, confirmed)) = parse_download_request(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            if matches!(record.status.as_str(), "running" | "pending") {
                return json_resp(json!({"ok": false, "error": "Download is still in progress."}));
            }
            let path = Path::new(&record.path);
            if record.path.trim().is_empty() || !path.is_file() {
                if let Ok(g) = storage.lock() {
                    g.mark_download_missing(id);
                }
                let _ = proxy.send_event(UserEvent::DownloadsChanged);
                return json_resp(json!({"ok": false, "error": "File no longer exists at its saved location."}));
            }
            if downloads::is_executable_file(path) && !confirmed {
                return json_resp(json!({"ok": false, "error": "Confirmation required before opening executable files."}));
            }
            match downloads::open_file(path) {
                Ok(()) => json_resp(json!({"ok": true})),
                Err(error) => json_resp(json!({"ok": false, "error": error})),
            }
        }
        ("POST", "/api/downloads/drag") => {
            let Some(id) = parse_download_id(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            if let Err(error) = downloads::validate_draggable_download(&record.status, Path::new(&record.path)) {
                if record.status == "completed" && !Path::new(&record.path).is_file() {
                    if let Ok(g) = storage.lock() {
                        g.mark_download_missing(id);
                    }
                    let _ = proxy.send_event(UserEvent::DownloadsChanged);
                }
                return json_resp(json!({"ok": false, "error": error}));
            }
            if proxy.send_event(UserEvent::StartDownloadDrag { id }).is_err() {
                return json_resp(json!({"ok": false, "error": "Could not start drag operation."}));
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/downloads/show-in-folder") => {
            let Some(id) = parse_download_id(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            let path = Path::new(&record.path);
            if record.path.trim().is_empty() {
                return json_resp(json!({"ok": false, "error": "No saved file path for this download."}));
            }
            if !path.exists() {
                if record.status == "completed" || record.status == "missing" {
                    if let Ok(g) = storage.lock() {
                        g.mark_download_missing(id);
                    }
                    let _ = proxy.send_event(UserEvent::DownloadsChanged);
                }
                if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                    return match downloads::open_folder(parent) {
                        Ok(()) => json_resp(json!({"ok": true, "error": "File no longer exists; opened containing folder."})),
                        Err(error) => json_resp(json!({"ok": false, "error": error})),
                    };
                }
                return json_resp(json!({"ok": false, "error": "File and containing folder no longer exist."}));
            }
            match downloads::show_in_folder(path) {
                Ok(()) => json_resp(json!({"ok": true})),
                Err(error) => json_resp(json!({"ok": false, "error": error})),
            }
        }
        ("POST", "/api/downloads/delete-file") => {
            let Some((id, confirmed)) = parse_download_request(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            if !confirmed {
                return json_resp(json!({"ok": false, "error": "Explicit confirmation is required to delete a downloaded file."}));
            }
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            if matches!(record.status.as_str(), "running" | "pending") {
                return json_resp(json!({"ok": false, "error": "Cannot delete a file while its download is in progress."}));
            }
            if record.path.trim().is_empty() {
                return json_resp(json!({"ok": false, "error": "No saved file path for this download."}));
            }
            let path = Path::new(&record.path);
            if !path.exists() {
                if let Ok(g) = storage.lock() {
                    g.mark_download_missing(id);
                }
                let _ = proxy.send_event(UserEvent::DownloadsChanged);
                return json_resp(json!({"ok": false, "error": "File no longer exists at its saved location."}));
            }
            match downloads::delete_file(path) {
                Ok(()) => {
                    if let Ok(g) = storage.lock() {
                        g.delete_download(id);
                    }
                    let _ = proxy.send_event(UserEvent::DownloadsChanged);
                    json_resp(json!({"ok": true}))
                }
                Err(error) => json_resp(json!({"ok": false, "error": error})),
            }
        }
        ("POST", "/api/downloads/retry") => {
            let Some(id) = parse_download_id(req.body()) else {
                return json_resp(json!({"ok": false, "error": "Invalid download id."}));
            };
            let record = storage.lock().ok().and_then(|g| g.get_download(id));
            let Some(record) = record else {
                return json_resp(json!({"ok": false, "error": "Download not found."}));
            };
            let retryable = matches!(record.status.as_str(), "failed" | "cancelled" | "interrupted")
                && parse_safe_http_url(&record.url).is_some();
            if !retryable {
                return json_resp(json!({"ok": false, "error": "This download cannot be retried safely."}));
            }
            let active_same_url = storage
                .lock()
                .ok()
                .map(|g| {
                    g.list_downloads().iter().any(|d| {
                        matches!(d.status.as_str(), "running" | "pending")
                            && same_retry_target(&d.url, &record.url)
                    })
                })
                .unwrap_or(false);
            if active_same_url {
                return json_resp(json!({"ok": false, "error": "A download for this URL is already in progress."}));
            }
            if !reserve_retry(&record.url) {
                return json_resp(json!({"ok": false, "error": "A download for this URL is already in progress."}));
            }
            if proxy.send_event(UserEvent::RetryDownload { id }).is_err() {
                release_retry_reservation(&record.url);
                return json_resp(json!({"ok": false, "error": "Retry could not be started."}));
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/downloads/open-folder") => {
            let dir = storage
                .lock()
                .map(|g| downloads::resolve_downloads_dir(&g.load_settings().download_dir))
                .unwrap_or_else(|_| downloads::default_downloads_dir());
            match downloads::open_folder(&dir) {
                Ok(()) => json_resp(json!({"ok": true})),
                Err(error) => json_resp(json!({"ok": false, "error": error})),
            }
        }
        _ if is_api => api_error_response(
            wry::http::StatusCode::NOT_FOUND,
            "API route not found.",
        ),
        _ if is_trusted_internal_path(path) => {
            let Ok(nonce) = random_hex(16) else {
                return api_error_response(
                    wry::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Unable to initialize secure UI.",
                );
            };
            internal_html_response(
                index_html_with_token(&auth.token, &nonce),
                internal_html_csp(Some(&nonce)),
            )
        }
        _ => not_found_response(),
    }
}

/// Content-tab protocol boundary: never receives `ApiAuth`, never dispatches API routes,
/// and never serves token-bearing HTML.
fn build_content_protocol_response(req: wry::http::Request<Vec<u8>>) -> ProtocolResponse {
    let path = req.uri().path();
    let is_api = path == "/api" || path.starts_with("/api/");
    if is_api {
        return api_error_response(
            wry::http::StatusCode::FORBIDDEN,
            "API is unavailable to content tabs.",
        );
    }
    if let Some(resp) = static_asset_response(path) {
        return resp;
    }
    if is_trusted_internal_path(path) {
        return internal_html_response(index_html_without_token(), internal_html_csp(None));
    }
    not_found_response()
}

fn resolve_data_dir() -> std::path::PathBuf {
    if let Some(custom) = std::env::var_os("NUVORA_DATA_DIR") {
        let p = std::path::PathBuf::from(custom);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = std::path::PathBuf::from(local);
        if !p.as_os_str().is_empty() {
            return p.join("Nuvora");
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let p = std::path::PathBuf::from(appdata);
        if !p.as_os_str().is_empty() {
            return p.join("Nuvora");
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("NuvoraData")))
        .unwrap_or_else(|| std::path::PathBuf::from("NuvoraData"))
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = resolve_data_dir();
    std::fs::create_dir_all(&data)?;
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));

    let smoke_enabled = std::env::var("NUVORA_SMOKE_TEST").as_deref() == Ok("1");
    if smoke_enabled {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            eprintln!("smoke test timed out waiting for WebView2 + React readiness");
            std::process::exit(2);
        });
    }

    let raw_storage = Storage::open(&data.join("nuvora.db")).or_else(|_| Storage::in_memory())?;
    raw_storage.recover_downloads();
    let initial_settings = raw_storage.load_settings();
    let initial_session = raw_storage.load_session();
    let storage = Arc::new(Mutex::new(raw_storage));

    let blocker = AdBlocker::new_with_background_sync(&data);
    let adblock_enabled = Arc::new(AtomicBool::new(initial_settings.adblock_enabled));
    let suggest_cache = SuggestCache::new();

    let ipc_secret = generate_ipc_secret().map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("OS CSPRNG unavailable for IPC secret: {e}"),
        )
    })?;
    let api_token = generate_api_token().map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("OS CSPRNG unavailable for API token: {e}"),
        )
    })?;
    let api_auth = Arc::new(ApiAuth::new(&api_token, dev_origin_from_env()));
    let ui_token_script = build_ui_token_script(&api_token, &api_auth);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let app_icon = Icon::from_rgba(include_bytes!("../../ui/icon.rgba").to_vec(), 64, 64).ok();

    let window = WindowBuilder::new()
        .with_title("Nuvora")
        .with_window_icon(app_icon)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_min_inner_size(LogicalSize::new(520.0, 360.0))
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .build(&event_loop)?;

    let menu_win = WindowBuilder::new()
        .with_title("Nuvora Menu")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_always_on_top(true)
        .with_skip_taskbar(true)
        .with_inner_size(LogicalSize::new(MENU_W, MENU_H))
        .build(&event_loop)?;

    let omni_win = WindowBuilder::new()
        .with_title("Nuvora Omnibox")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_focused(false)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(true)
        .with_owner_window(window.hwnd())
        .with_inner_size(LogicalSize::new(560.0, 220.0))
        .build(&event_loop)?;
    configure_noactivate_popup(&omni_win);

    let dl_win = WindowBuilder::new()
        .with_title("Nuvora Downloads")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_focused(false)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(true)
        .with_owner_window(window.hwnd())
        .with_inner_size(LogicalSize::new(340.0, 260.0))
        .build(&event_loop)?;
    configure_noactivate_popup(&dl_win);

    let p_chrome = proxy.clone();
    let st_chrome = Arc::clone(&storage);
    let sc_chrome = Arc::clone(&suggest_cache);
    let pr_chrome = EventSink::from_proxy(proxy.clone());
    let auth_chrome = Arc::clone(&api_auth);
    let nav_chrome = Arc::clone(&api_auth);
    let chrome = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_initialization_script(&ui_token_script)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_trusted_ui_protocol_response(req, &st_chrome, &sc_chrome, &pr_chrome, &auth_chrome)
        })
        .with_navigation_handler(move |url| is_allowed_ui_surface_navigation(&url, &nav_chrome))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(&ui_surface_url("chrome"))
        .with_bounds(rect(0.0, 0.0, logical_size(&window).0, TAB_ROW_H + NAV_BAR_H))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_chrome.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let p_vtabs = proxy.clone();
    let st_vtabs = Arc::clone(&storage);
    let sc_vtabs = Arc::clone(&suggest_cache);
    let pr_vtabs = EventSink::from_proxy(proxy.clone());
    let auth_vtabs = Arc::clone(&api_auth);
    let nav_vtabs = Arc::clone(&api_auth);
    let vtabs = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_initialization_script(&ui_token_script)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_trusted_ui_protocol_response(req, &st_vtabs, &sc_vtabs, &pr_vtabs, &auth_vtabs)
        })
        .with_navigation_handler(move |url| is_allowed_ui_surface_navigation(&url, &nav_vtabs))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(&ui_surface_url("vtabs"))
        .with_bounds(rect(0.0, NAV_BAR_H, VTABS_W, 700.0))
        .with_visible(initial_settings.vertical_tabs)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_vtabs.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let p_menu = proxy.clone();
    let st_menu = Arc::clone(&storage);
    let sc_menu = Arc::clone(&suggest_cache);
    let pr_menu = EventSink::from_proxy(proxy.clone());
    let auth_menu = Arc::clone(&api_auth);
    let nav_menu = Arc::clone(&api_auth);
    let menu_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_initialization_script(&ui_token_script)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_trusted_ui_protocol_response(req, &st_menu, &sc_menu, &pr_menu, &auth_menu)
        })
        .with_navigation_handler(move |url| is_allowed_ui_surface_navigation(&url, &nav_menu))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(&ui_surface_url("menu"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_menu.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&menu_win)?;

    let p_omni = proxy.clone();
    let st_omni = Arc::clone(&storage);
    let sc_omni = Arc::clone(&suggest_cache);
    let pr_omni = EventSink::from_proxy(proxy.clone());
    let auth_omni = Arc::clone(&api_auth);
    let nav_omni = Arc::clone(&api_auth);
    let omni_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_initialization_script(&ui_token_script)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_trusted_ui_protocol_response(req, &st_omni, &sc_omni, &pr_omni, &auth_omni)
        })
        .with_navigation_handler(move |url| is_allowed_ui_surface_navigation(&url, &nav_omni))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(&ui_surface_url("omnibox"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_omni.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&omni_win)?;

    let p_dl = proxy.clone();
    let st_dl = Arc::clone(&storage);
    let sc_dl = Arc::clone(&suggest_cache);
    let pr_dl = EventSink::from_proxy(proxy.clone());
    let auth_dl = Arc::clone(&api_auth);
    let nav_dl = Arc::clone(&api_auth);
    let dl_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_initialization_script(&ui_token_script)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_trusted_ui_protocol_response(req, &st_dl, &sc_dl, &pr_dl, &auth_dl)
        })
        .with_navigation_handler(move |url| is_allowed_ui_surface_navigation(&url, &nav_dl))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(&ui_surface_url("downloads-popup"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_dl.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&dl_win)?;

    engine::attach_accelerator_shortcuts(&chrome, proxy.clone(), true);
    engine::attach_accelerator_shortcuts(&vtabs, proxy.clone(), true);
    engine::attach_accelerator_shortcuts(&menu_wv, proxy.clone(), true);

    let mut b = Browser {
        window,
        chrome,
        vtabs,
        menu_win,
        menu_wv,
        menu_open: false,
        menu_opened_at: Instant::now(),
        omni_win,
        omni_wv,
        omni_open: false,
        omni_query: String::new(),
        omni_anchor: (120.0, 74.0, 520.0),
        omni_items: Vec::new(),
        omni_selected: 0,
        dl_win,
        dl_wv,
        dl_mode: DownloadPopupMode::Hidden,
        dl_anchor: (0.0, 0.0),
        dl_anchor_set: false,
        dl_gen: 0,
        dl_opened_at: Instant::now(),
        dl_closed_at: Instant::now() - Duration::from_secs(10),
        dl_dragging: false,
        dl_toast_ids: Vec::new(),
        suggest_cache,
        ipc_secret,
        api_auth,
        last_layout: Cell::new((0, 0, 0, 0)),
        proxy,
        tabs: Vec::new(),
        retired_tabs: Vec::new(),
        popups: Vec::new(),
        next_popup_id: 1,
        preclosed_tab: None,
        closed_tabs: Vec::new(),
        active: 0,
        next_id: 1,
        blocker,
        adblock_enabled,
        unsaved_blocks: 0,
        storage,
        active_downloads: HashMap::new(),
        retry_contexts: Vec::new(),
        download_ui_at: Instant::now(),
        settings: initial_settings,
        f11_fullscreen: false,
        html_fullscreen_tab: None,
        smoke: smoke_enabled.then(|| SmokeState {
            data_dir: data.clone(),
            ui_ready: false,
            tab_loaded: false,
            completed: false,
        }),
    };

    let cli_urls: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .filter_map(|arg| {
            let trimmed = arg.trim();
            if trimmed.is_empty() {
                return None;
            }
            let p = std::path::Path::new(trimmed);
            if p.exists() {
                url::Url::from_file_path(p).ok().map(|u| u.to_string())
            } else {
                Some(omnibox::resolve_with_engine(trimmed, &b.settings.search_engine))
            }
        })
        .collect();

    let startup_urls: Vec<String> = if !cli_urls.is_empty() {
        cli_urls
    } else {
        match b.settings.startup_mode.as_str() {
            "continue" if !initial_session.is_empty() => initial_session,
            "custom" => b
                .settings
                .startup_urls
                .split(|c| c == ',' || c == '\n')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| omnibox::resolve_with_engine(s, &b.settings.search_engine))
                .collect(),
            _ => vec![HOME.to_string()],
        }
    };
    if startup_urls.is_empty() {
        b.new_tab(HOME, false)?;
    } else {
        for u in startup_urls {
            b.new_tab(&u, false)?;
        }
    }

    let main_id = b.window.id();
    let menu_id = b.menu_win.id();
    let dl_id = b.dl_win.id();

    event_loop.run(move |event, elwt, cf| {
        *cf = ControlFlow::Wait;
        match event {
            Event::WindowEvent { window_id, event, .. } if window_id == main_id => match event {
                WindowEvent::CloseRequested => {
                    b.on_exit();
                    *cf = ControlFlow::Exit;
                }
                WindowEvent::Resized(_) => {
                    b.hide_menu();
                    b.hide_omnibox();
                    b.hide_download_popup();
                    b.layout();
                    b.sync_ui();
                }
                WindowEvent::Moved(_) => {
                    b.hide_menu();
                    b.hide_omnibox();
                    b.hide_download_popup();
                }
                WindowEvent::Focused(false) => {
                    b.hide_omnibox();
                }
                WindowEvent::KeyboardInput { event, is_synthetic: false, .. }
                    if event.state == ElementState::Pressed && !event.repeat =>
                {
                    match event.physical_key {
                        KeyCode::F11 => b.dispatch_command(UiCommand::Fullscreen),
                        KeyCode::F12 => b.dispatch_command(UiCommand::DevTools),
                        KeyCode::F5 => b.dispatch_command(UiCommand::Reload),
                        KeyCode::F6 => b.dispatch_command(UiCommand::FocusOmnibox),
                        KeyCode::Escape => b.handle(UserEvent::EscapeKey),
                        _ => {}
                    }
                }
                _ => {}
            },
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. }
                if b.popups.iter().any(|p| p.window.id() == window_id) =>
            {
                b.close_popup_by_window_id(window_id);
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == menu_id => {
                if b.menu_opened_at.elapsed() >= Duration::from_millis(280) {
                    b.hide_menu();
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == dl_id => {
                if !b.dl_dragging
                    && b.dl_mode == DownloadPopupMode::Click
                    && b.dl_opened_at.elapsed() >= Duration::from_millis(280)
                {
                    b.hide_download_popup();
                }
            }
            Event::UserEvent(UserEvent::CreatePopupWindow { req_id, opener_id, url, private, width, height }) => {
                b.create_popup_window(elwt, req_id, opener_id, &url, private, width, height);
            }
            Event::UserEvent(UserEvent::Exit) => {
                b.hide_menu();
                b.hide_omnibox();
                b.on_exit();
                *cf = ControlFlow::Exit;
            }
            Event::UserEvent(e) => b.handle(e),
            _ => {}
        }
    });
}

impl Browser {
    fn maybe_complete_smoke(&mut self) {
        let Some(s) = &mut self.smoke else {
            return;
        };
        if s.completed || !s.ui_ready || !s.tab_loaded {
            return;
        }
        s.completed = true;
        let data_dir = s.data_dir.clone();

        if std::env::var("NUVORA_SMOKE_MUTATE").as_deref() == Ok("1") {
            self.settings.profile_name = "Nuvora Verified".to_string();
            if let Ok(g) = self.storage.lock() {
                let _ = g.save_settings(&self.settings);
                if !g.is_bookmarked("https://github.com/detonnn/Nuvora") {
                    g.toggle_bookmark("https://github.com/detonnn/Nuvora", "Nuvora GitHub");
                }
                let _ = g.add_history("https://github.com/detonnn/Nuvora", "Nuvora GitHub");
            }
        }

        let (bookmarks_count, history_count, profile_name) = self
            .storage
            .lock()
            .map(|g| {
                (
                    g.list_bookmarks().len(),
                    g.list_history(50).len(),
                    g.load_settings().profile_name,
                )
            })
            .unwrap_or((0, 0, String::new()));

        let active_url = self
            .tabs
            .get(self.active)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        let wv_ver = wry::webview_version().unwrap_or_default();

        let report = json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "webview2_version": wv_ver,
            "ui_ready": true,
            "tab_loaded": true,
            "active_url": active_url,
            "profile_name": profile_name,
            "bookmarks_count": bookmarks_count,
            "history_count": history_count,
        });
        let _ = std::fs::write(data_dir.join("smoke_ok.json"), report.to_string());
        let _ = self.proxy.send_event(UserEvent::Exit);
    }

    fn flush_blocked_counter(&mut self) {
        if self.unsaved_blocks == 0 {
            return;
        }
        let delta = self.unsaved_blocks;
        self.unsaved_blocks = 0;
        if let Ok(g) = self.storage.lock() {
            let mut s = g.load_settings();
            s.trackers_blocked += delta;
            let _ = g.save_settings(&s);
            self.settings.trackers_blocked = s.trackers_blocked;
        }
    }

    fn on_exit(&mut self) {
        engine::drain_pending_popups();
        self.popups.clear();
        self.flush_blocked_counter();
        let urls: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| !t.private && !t.url.is_empty())
            .map(|t| t.url.clone())
            .collect();
        if let Ok(g) = self.storage.lock() {
            g.save_session(&urls);
            if self.settings.clear_on_exit {
                g.clear_history();
            }
            g.recover_downloads();
        }
    }

    fn show_bookmarks_bar(&self) -> bool {
        match self.settings.bookmarks_bar.as_str() {
            "always" => true,
            "never" => false,
            _ => self.tabs.get(self.active).map_or(true, |t| omnibox::is_newtab(&t.url)),
        }
    }

    fn is_fullscreen(&self) -> bool {
        self.f11_fullscreen || self.html_fullscreen_tab.is_some()
    }

    fn sync_fullscreen_layout(&mut self) {
        let want_fs = self.is_fullscreen();
        if want_fs && self.window.fullscreen().is_none() {
            self.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else if !want_fs && self.window.fullscreen().is_some() {
            self.window.set_fullscreen(None);
        }
        self.last_layout.set((0, 0, 0, 0));
        self.layout();
        self.sync_ui();
    }

    fn exit_html_fullscreen_if_needed(&mut self) {
        if let Some(fs_id) = self.html_fullscreen_tab.take() {
            if let Some(i) = self.index(fs_id) {
                engine::exit_dom_fullscreen(&self.tabs[i].webview);
            }
            self.sync_fullscreen_layout();
        }
    }

    fn exit_all_fullscreen(&mut self) {
        if !self.is_fullscreen() && self.window.fullscreen().is_none() {
            return;
        }
        if let Some(fs_id) = self.html_fullscreen_tab.take() {
            if let Some(i) = self.index(fs_id) {
                engine::exit_dom_fullscreen(&self.tabs[i].webview);
            }
        }
        self.f11_fullscreen = false;
        self.sync_fullscreen_layout();
    }

    fn top_height(&self) -> f64 {
        if self.is_fullscreen() {
            return 0.0;
        }
        let tabs_h = if self.settings.vertical_tabs { 0.0 } else { TAB_ROW_H };
        let bm_h = if self.show_bookmarks_bar() { BM_BAR_H } else { 0.0 };
        tabs_h + NAV_BAR_H + bm_h
    }

    fn side_width(&self) -> f64 {
        if self.is_fullscreen() || !self.settings.vertical_tabs {
            0.0
        } else {
            VTABS_W
        }
    }

    fn content_rect(&self) -> Rect {
        let (w, h) = logical_size(&self.window);
        let top = self.top_height();
        let side = self.side_width();
        rect(side, top, w - side, h - top)
    }

    fn layout(&self) {
        let (w, h) = logical_size(&self.window);
        let fs = self.is_fullscreen();
        let top = self.top_height();
        let side = self.side_width();
        let key = (w as u32, h as u32, top as u32, side as u32 + if fs { 10_000 } else { 0 });
        if self.last_layout.get() == key {
            return;
        }
        self.last_layout.set(key);

        let _ = self.chrome.set_visible(!fs);
        if !fs {
            let _ = self.chrome.set_bounds(rect(0.0, 0.0, w, top));
        }
        let show_vtabs = !fs && self.settings.vertical_tabs;
        let _ = self.vtabs.set_visible(show_vtabs);
        if show_vtabs {
            let _ = self.vtabs.set_bounds(rect(0.0, top, side, h - top));
        }
        let r = self.content_rect();
        for t in &self.tabs {
            let _ = t.webview.set_bounds(r);
        }
    }

    fn position_menu(&self, expanded: bool) {
        let scale = self.window.scale_factor();
        let pos = self.window.inner_position().unwrap_or(PhysicalPosition::new(100, 100));
        let (win_w, _) = logical_size(&self.window);
        let mw = if expanded { MENU_EXPANDED_W } else { MENU_W };
        let right_offset = if self.settings.vertical_tabs { 146.0 } else { 8.0 };
        let lx = (pos.x as f64 / scale) + win_w - mw - right_offset;
        let ly = (pos.y as f64 / scale) + self.top_height() + 4.0;
        self.menu_win.set_inner_size(LogicalSize::new(mw, MENU_H));
        self.menu_win.set_outer_position(LogicalPosition::new(lx.max(0.0), ly.max(0.0)));
    }

    fn open_menu(&mut self) {
        self.hide_omnibox();
        if self.menu_open {
            self.hide_menu();
            return;
        }
        let hist = self.storage.lock().map(|g| g.list_history(12)).unwrap_or_default();
        let zoom = self.tabs.get(self.active).map_or(100, |t| t.zoom);
        let payload = json!({ "zoom": zoom, "history": hist, "resetSub": true });
        let _ = self.menu_wv.evaluate_script(&format!("window.renderMenu&&window.renderMenu({payload})"));
        self.menu_opened_at = Instant::now();
        self.menu_open = true;
        self.position_menu(false);
        self.menu_win.set_visible(true);
        self.menu_win.set_focus();
        let _ = self.menu_wv.focus();
        self.sync_ui();
    }

    fn hide_menu(&mut self) {
        if self.menu_open {
            self.menu_win.set_visible(false);
            self.menu_open = false;
            self.sync_ui();
        }
    }

    fn hide_omnibox(&mut self) {
        if self.omni_open {
            set_noactivate_popup_visible(&self.omni_win, false);
            self.omni_open = false;
            self.omni_selected = 0;
        }
    }

    fn hide_download_popup(&mut self) {
        if self.dl_mode != DownloadPopupMode::Hidden {
            self.dl_mode = DownloadPopupMode::Hidden;
            self.dl_closed_at = Instant::now();
            self.dl_toast_ids.clear();
            self.dl_gen += 1;
            set_noactivate_popup_visible(&self.dl_win, false);
        }
    }

    fn render_download_popup(&mut self, mode: DownloadPopupMode) {
        let downloads: Vec<_> = self
            .storage
            .lock()
            .map(|g| {
                g.reconcile_download_files();
                g.list_downloads().iter().map(download_to_json).collect()
            })
            .unwrap_or_default();

        let item_count = match mode {
            DownloadPopupMode::Toast => self.dl_toast_ids.len().clamp(1, 3),
            DownloadPopupMode::Click => downloads.len().clamp(1, 6),
            DownloadPopupMode::Hidden => 0,
        };
        let (win_w, _) = logical_size(&self.window);
        let pop_w: f64 = (if mode == DownloadPopupMode::Toast { 348.0_f64 } else { 360.0_f64 })
            .min((win_w - 16.0).max(260.0));
        let pop_h = match mode {
            DownloadPopupMode::Toast => (item_count as f64 * 64.0 + 14.0).clamp(74.0, 210.0),
            DownloadPopupMode::Click => (item_count as f64 * 62.0 + 96.0).clamp(186.0, 470.0),
            DownloadPopupMode::Hidden => 0.0,
        };

        let scale = self.window.scale_factor();
        let pos = self.window.inner_position().unwrap_or(PhysicalPosition::new(100, 100));
        let right_inset = if self.settings.vertical_tabs { 172.0 } else { 78.0 };
        let (ax, ay) = if self.dl_anchor_set && self.dl_anchor.0 > 0.0 && self.dl_anchor.0 <= win_w {
            self.dl_anchor
        } else {
            ((win_w - right_inset).max(pop_w + 8.0), self.top_height())
        };
        // Right-align the popup/notification directly under the download toolbar button.
        let clamped_x = (ax - pop_w).clamp(8.0, (win_w - pop_w - 8.0).max(8.0));
        let lx = (pos.x as f64 / scale) + clamped_x;
        let ly = (pos.y as f64 / scale) + ay.max(NAV_BAR_H) + 4.0;

        self.dl_win.set_inner_size(LogicalSize::new(pop_w, pop_h));
        self.dl_win.set_outer_position(LogicalPosition::new(lx.max(0.0), ly.max(0.0)));

        let payload = json!({
            "mode": mode.as_str(),
            "downloads": downloads,
            "toastIds": self.dl_toast_ids,
            "theme": self.settings.theme,
        });
        let _ = self.dl_wv.evaluate_script(&format!(
            "window.renderDownloadPopup&&window.renderDownloadPopup({payload})"
        ));
        let was_hidden = self.dl_mode == DownloadPopupMode::Hidden;
        let was_toast = self.dl_mode == DownloadPopupMode::Toast;
        self.dl_mode = mode;
        if was_hidden || (mode == DownloadPopupMode::Click && was_toast) {
            self.dl_opened_at = Instant::now();
            if mode == DownloadPopupMode::Click {
                set_popup_activatable(&self.dl_win, true);
                self.dl_win.set_visible(true);
                self.dl_win.set_focus();
                let _ = self.dl_wv.focus();
            } else {
                set_popup_activatable(&self.dl_win, false);
                set_noactivate_popup_visible(&self.dl_win, true);
            }
        }
    }

    fn show_download_toast(&mut self, db_id: i64, duration_secs: u64) {
        if self.is_fullscreen() {
            return;
        }
        // Never interrupt an already-open Recent Downloads popup; refresh it in place.
        if self.dl_mode == DownloadPopupMode::Click {
            self.render_download_popup(DownloadPopupMode::Click);
            return;
        }
        if !self.dl_toast_ids.contains(&db_id) {
            self.dl_toast_ids.insert(0, db_id);
            self.dl_toast_ids.truncate(3);
        }
        self.dl_gen += 1;
        let gen = self.dl_gen;
        self.render_download_popup(DownloadPopupMode::Toast);
        let p_hide = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(duration_secs));
            let _ = p_hide.send_event(UserEvent::HideDownloadToastIfMatch(gen));
        });
    }

    fn render_omnibox_popup(&mut self, reset_selection: bool) {
        if !self.settings.autocomplete || self.is_fullscreen() {
            self.hide_omnibox();
            return;
        }
        let items = self
            .storage
            .lock()
            .map(|g| {
                suggest::build_suggestions(&self.omni_query, &self.settings, &g, &self.suggest_cache)
            })
            .unwrap_or_default();

        if items.is_empty() {
            self.omni_items.clear();
            self.hide_omnibox();
            return;
        }

        if reset_selection {
            self.omni_selected = 0;
        } else if self.omni_selected >= items.len() as i32 {
            self.omni_selected = (items.len() as i32 - 1).max(0);
        }
        self.omni_items = items;

        let scale = self.window.scale_factor();
        let pos = self.window.inner_position().unwrap_or(PhysicalPosition::new(100, 100));
        let (ax, ay, aw) = self.omni_anchor;
        let pop_w = aw.clamp(340.0, 920.0);
        let pop_h = (self.omni_items.len() as f64 * 42.0 + 12.0).clamp(54.0, 360.0);
        let lx = (pos.x as f64 / scale) + ax;
        let ly = (pos.y as f64 / scale) + ay + 4.0;

        self.omni_win.set_inner_size(LogicalSize::new(pop_w, pop_h));
        self.omni_win
            .set_outer_position(LogicalPosition::new(lx.max(0.0), ly.max(0.0)));

        let payload = json!({
            "items": self.omni_items,
            "selected": self.omni_selected,
        });
        let _ = self
            .omni_wv
            .evaluate_script(&format!("window.renderOmni&&window.renderOmni({payload})"));

        if !self.omni_open {
            self.omni_open = true;
            set_noactivate_popup_visible(&self.omni_win, true);
        }
    }

    fn update_omnibox(&mut self, query: String, x: f64, y: f64, width: f64) {
        self.hide_menu();
        self.omni_query = query.clone();
        if width > 50.0 {
            self.omni_anchor = (x, y, width);
        }
        self.render_omnibox_popup(true);

        let is_priv = self.tabs.get(self.active).map_or(false, |t| t.private);
        if !is_priv && self.settings.autocomplete {
            let p_live = self.proxy.clone();
            self.suggest_cache.spawn_live_fetch(
                &query,
                &self.settings.search_engine,
                move |ready_q| {
                    let _ = p_live.send_event(UserEvent::LiveSuggestionsReady(ready_q));
                },
            );
        }
    }

    fn move_omnibox_selection(&mut self, delta: i32) {
        if !self.omni_open || self.omni_items.is_empty() {
            return;
        }
        let len = self.omni_items.len() as i32;
        self.omni_selected = (self.omni_selected + delta).rem_euclid(len);
        let payload = json!({
            "items": self.omni_items,
            "selected": self.omni_selected,
        });
        let _ = self
            .omni_wv
            .evaluate_script(&format!("window.renderOmni&&window.renderOmni({payload})"));

        if let Some(item) = self.omni_items.get(self.omni_selected as usize) {
            if item.command.is_none() {
                if let Ok(val_json) = serde_json::to_string(&item.value) {
                    let _ = self
                        .chrome
                        .evaluate_script(&format!("window.setOmniPreview&&window.setOmniPreview({val_json})"));
                }
            }
        }
    }

    fn execute_omnibox_choice(&mut self, index: usize) {
        let Some(item) = self.omni_items.get(index).cloned() else {
            self.hide_omnibox();
            return;
        };
        self.hide_omnibox();
        let _ = self.chrome.evaluate_script("window.blurUrl&&window.blurUrl()");

        if let Some(cmd_str) = item.command {
            if let Some(parsed) = parse_ipc_message(&cmd_str) {
                self.dispatch_command(parsed);
            }
            return;
        }

        let target_url = omnibox::resolve_with_engine(&item.value, &self.settings.search_engine);
        self.navigate_active_to(&target_url);
    }

    fn create_popup_window(
        &mut self,
        elwt: &EventLoopWindowTarget<UserEvent>,
        req_id: u64,
        _opener_id: u32,
        initial_url: &str,
        private: bool,
        width: f64,
        height: f64,
    ) {
        // Bound concurrent popup windows to avoid runaway popup storms.
        if self.popups.len() >= 8 {
            engine::fulfill_pending_popup(req_id, None);
            return;
        }
        let popup_id = self.next_popup_id;
        self.next_popup_id += 1;

        let scale = self.window.scale_factor();
        let main_pos = self.window.inner_position().unwrap_or(PhysicalPosition::new(100, 100));
        let (main_w, main_h) = logical_size(&self.window);
        let lx = (main_pos.x as f64 / scale) + ((main_w - width) / 2.0).max(0.0);
        let ly = (main_pos.y as f64 / scale) + ((main_h - height) / 2.0).max(0.0);

        let title = if private {
            "Nuvora Private — Sign in"
        } else {
            "Nuvora"
        };
        let Ok(popup_win) = WindowBuilder::new()
            .with_title(title)
            .with_decorations(true)
            .with_resizable(true)
            .with_visible(true)
            .with_owner_window(self.window.hwnd())
            .with_inner_size(LogicalSize::new(width, height))
            .with_position(LogicalPosition::new(lx, ly))
            .build(elwt)
        else {
            engine::fulfill_pending_popup(req_id, None);
            return;
        };

        let p_title = self.proxy.clone();
        let p_tab = self.proxy.clone();
        let built = WebViewBuilder::new()
            .with_background_color(DARK_BG)
            .with_incognito(private)
            .with_devtools(true)
            .with_document_title_changed_handler(move |t| {
                let _ = p_title.send_event(UserEvent::PopupTitle { popup_id, title: t });
            })
            .with_navigation_handler(move |raw_url| {
                if raw_url.eq_ignore_ascii_case("about:blank") {
                    return true;
                }
                is_allowed_content_navigation(&raw_url)
            })
            .with_new_window_req_handler(move |popup_url, _features| {
                if is_allowed_content_navigation(&popup_url) {
                    let _ = p_tab.send_event(UserEvent::OpenPopupTab {
                        opener_id: 0,
                        url: popup_url,
                        private,
                        trusted: false,
                    });
                }
                NewWindowResponse::Deny
            })
            .build(&popup_win);

        match built {
            Ok(wv) => {
                engine::attach_popup_hooks(
                    popup_id,
                    &wv,
                    Arc::clone(&self.blocker),
                    Arc::clone(&self.adblock_enabled),
                    self.proxy.clone(),
                );
                // Hand the live CoreWebView2 back to WebView2 so window.opener & postMessage work.
                engine::fulfill_pending_popup(req_id, Some(&wv));
                if !initial_url.is_empty()
                    && !initial_url.eq_ignore_ascii_case("about:blank")
                    && is_allowed_content_navigation(initial_url)
                {
                    let _ = wv.load_url(initial_url);
                }
                popup_win.set_focus();
                self.popups.push(PopupWindow {
                    id: popup_id,
                    window: popup_win,
                    _webview: wv,
                });
            }
            Err(_) => {
                engine::fulfill_pending_popup(req_id, None);
            }
        }
    }

    fn close_popup_by_id(&mut self, popup_id: u32) {
        if let Some(pos) = self.popups.iter().position(|p| p.id == popup_id) {
            let popup = self.popups.remove(pos);
            drop(popup);
        }
    }

    fn close_popup_by_window_id(&mut self, window_id: tao::window::WindowId) {
        if let Some(pos) = self.popups.iter().position(|p| p.window.id() == window_id) {
            let popup = self.popups.remove(pos);
            drop(popup);
        }
    }

    fn new_tab(&mut self, url: &str, private: bool) -> wry::Result<()> {
        let trusted = is_trusted_internal_url(url);
        self.build_new_tab(url, private, trusted, None)
    }

    fn new_content_tab(&mut self, url: &str, private: bool) -> wry::Result<()> {
        self.build_new_tab(url, private, false, None)
    }

    fn start_retry_download(&mut self, url: &str) -> wry::Result<WebView> {
        let webview = WebViewBuilder::new()
            .with_background_color(DARK_BG)
            .with_visible(false)
            .with_bounds(self.content_rect())
            .with_navigation_handler(|raw| is_allowed_content_navigation(&raw))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .build_as_child(&self.window)?;
        // Dedicated hidden content context: never touches tabs or active navigation.
        engine::attach_chromium_hooks(
            0,
            &webview,
            Arc::clone(&self.blocker),
            Arc::clone(&self.adblock_enabled),
            Arc::clone(&self.storage),
            self.proxy.clone(),
        );
        webview.load_url(url)?;
        Ok(webview)
    }

    fn navigate_active_to(&mut self, url: &str) {
        if is_trusted_internal_url(url) {
            if self.tabs.get(self.active).map_or(false, |t| t.trusted) {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(url);
                    let _ = t.webview.focus();
                }
            } else {
                self.open_or_focus_internal(url);
            }
            return;
        }
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.load_url(url);
            let _ = t.webview.focus();
        }
    }

    fn replace_trusted_tab_with_content(
        &mut self,
        old_id: u32,
        url: &str,
        private: bool,
    ) -> wry::Result<()> {
        let Some(idx) = self.index(old_id) else {
            return self.new_content_tab(url, private);
        };
        if !self.tabs[idx].trusted {
            return self.new_content_tab(url, private);
        }
        let old_was_active = idx == self.active;
        let prev_active_id = if old_was_active {
            None
        } else {
            self.tabs.get(self.active).map(|t| t.id)
        };
        let old = self.tabs.remove(idx);
        let _ = old.webview.set_visible(false);
        if old_was_active {
            self.active = idx.min(self.tabs.len().saturating_sub(1));
        } else if let Some(pid) = prev_active_id {
            if let Some(pi) = self.index(pid) {
                self.active = pi;
            }
        }
        let result = self.build_new_tab(url, private, false, Some(idx));
        if !old_was_active {
            if let Some(pid) = prev_active_id {
                if let Some(pi) = self.index(pid) {
                    self.active = pi;
                    self.show_active();
                }
            }
        }
        drop(old);
        result
    }

    fn build_new_tab(
        &mut self,
        url: &str,
        private: bool,
        trusted: bool,
        insert_at: Option<usize>,
    ) -> wry::Result<()> {
        self.hide_omnibox();
        let trusted = trusted && is_trusted_internal_url(url);
        let id = self.next_id;
        self.next_id += 1;
        let (p1, p2, p3, p_ipc) = (
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
        );
        let st_nav = Arc::clone(&self.storage);
        let secret_prefix = format!("{}:", self.ipc_secret);
        let init_js =
            shield_script::build_tab_init_script(id, &self.ipc_secret, self.settings.adblock_enabled);

        // Build hidden while another tab (or retired tab) is visible on screen so WebView2 warms up
        // off-screen and cross-swaps cleanly without any unpainted frame blink.
        let show_immediately = self.tabs.is_empty() && self.retired_tabs.is_empty();

        let mut builder = WebViewBuilder::new()
            .with_background_color(DARK_BG)
            .with_visible(show_immediately);
        let nav_auth = Arc::clone(&self.api_auth);
        if trusted {
            let pr_proto = EventSink::from_proxy(self.proxy.clone());
            let auth_proto = Arc::clone(&self.api_auth);
            let st_proto = Arc::clone(&self.storage);
            let sc_proto = Arc::clone(&self.suggest_cache);
            builder = builder
                .with_custom_protocol("brows".into(), move |_id, req| {
                    build_trusted_ui_protocol_response(req, &st_proto, &sc_proto, &pr_proto, &auth_proto)
                })
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny);
        } else {
            builder = builder.with_custom_protocol("brows".into(), move |_id, req| {
                build_content_protocol_response(req)
            });
        }
        let mut builder = builder
            .with_initialization_script(&init_js)
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                if let Some(cmd) = req.body().strip_prefix(&secret_prefix) {
                    if cmd == "shield:blocked" {
                        let _ = p_ipc.send_event(UserEvent::TrackerBlocked);
                    } else if let Some(json_payload) = cmd.strip_prefix("cosmetic:dom:") {
                        if let Ok(msg) = serde_json::from_str::<DomScanMsg>(json_payload) {
                            let _ = p_ipc.send_event(UserEvent::CosmeticDomScan {
                                id: msg.id,
                                url: msg.url,
                                classes: msg.c,
                                ids: msg.i,
                            });
                        }
                    } else {
                        let _ = p_ipc.send_event(UserEvent::Ipc(cmd.to_string()));
                    }
                }
            })
            .with_bounds(self.content_rect())
            .with_incognito(private)
            .with_devtools(true)
            .with_document_title_changed_handler(move |t| {
                let _ = p1.send_event(UserEvent::Title(id, t));
            })
            .with_on_page_load_handler(move |ev, url| {
                let _ = p2.send_event(UserEvent::Loading(id, matches!(ev, PageLoadEvent::Started), url));
            })
            .with_navigation_handler(move |raw_url| {
                if trusted {
                    if is_allowed_ui_surface_navigation(&raw_url, &nav_auth) {
                        return true;
                    }
                    if let Ok(u) = url::Url::parse(&raw_url) {
                        if matches!(u.scheme(), "http" | "https")
                            && u.host_str().is_some()
                            && u.username().is_empty()
                            && u.password().is_none()
                            && !is_privileged_protocol_url(&raw_url)
                        {
                            let clean = privacy_clean_url(&st_nav, &raw_url);
                            let _ = p3.send_event(UserEvent::OpenExternalTab {
                                replace_id: id,
                                url: clean,
                                private,
                            });
                        }
                    }
                    return false;
                }
                if !is_allowed_content_navigation(&raw_url) {
                    return false;
                }
                let clean = privacy_clean_url(&st_nav, &raw_url);
                if clean != raw_url {
                    let _ = p3.send_event(UserEvent::Navigate(id, clean));
                    return false;
                }
                true
            });

        if trusted {
            builder = builder.with_url(url);
        }

        let webview = builder.build_as_child(&self.window)?;

        // Attach WebView2 network & iframe adblock hooks BEFORE navigating external URLs
        engine::attach_chromium_hooks(
            id,
            &webview,
            Arc::clone(&self.blocker),
            Arc::clone(&self.adblock_enabled),
            Arc::clone(&self.storage),
            self.proxy.clone(),
        );
        if !trusted {
            engine::attach_new_window_handler(
                id,
                private,
                &webview,
                Arc::clone(&self.blocker),
                Arc::clone(&self.adblock_enabled),
                self.proxy.clone(),
            );
        }

        if !trusted {
            let _ = webview.load_url(url);
        }

        let tab = Tab {
            id,
            webview,
            title: String::new(),
            url: url.into(),
            private,
            trusted,
            loading: true,
            revealed: show_immediately,
            can_go_back: false,
            can_go_forward: false,
            zoom: 100,
        };
        if let Some(pos) = insert_at.filter(|pos| *pos <= self.tabs.len()) {
            self.tabs.insert(pos, tab);
            self.active = pos;
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
        self.layout();
        self.sync_ui();
        if omnibox::is_newtab(url) {
            self.focus_omnibox();
        }
        if !show_immediately {
            let p_rev = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(65));
                let _ = p_rev.send_event(UserEvent::RevealTab(id));
            });
        }
        Ok(())
    }

    fn reveal_tab(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if self.tabs[i].revealed && self.retired_tabs.is_empty() {
            return;
        }
        self.tabs[i].revealed = true;
        if i == self.active {
            self.layout();
            let _ = self.tabs[i].webview.set_visible(true);
            for (idx, t) in self.tabs.iter().enumerate() {
                if idx != self.active {
                    let _ = t.webview.set_visible(false);
                }
            }
            for old in self.retired_tabs.drain(..) {
                let _ = old.webview.set_visible(false);
                drop(old);
            }
            if !omnibox::is_newtab(&self.tabs[i].url) {
                let _ = self.tabs[i].webview.focus();
            }
        }
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn preclose_tab(&mut self, id: u32) {
        self.hide_omnibox();
        let Some(i) = self.index(id) else { return };
        if i == self.active && self.tabs.len() > 1 {
            let next = if i > 0 { i - 1 } else { 1 };
            self.active = next;
            self.tabs[next].revealed = true;
            self.layout();
            let _ = self.tabs[next].webview.set_visible(true);
            let _ = self.tabs[i].webview.set_visible(false);
            self.preclosed_tab = Some(id);
        }
    }

    fn close_tab(&mut self, id: u32) {
        self.hide_omnibox();
        if self.html_fullscreen_tab == Some(id) {
            self.html_fullscreen_tab = None;
            self.sync_fullscreen_layout();
        }
        let was_preclosed = self.preclosed_tab.take() == Some(id);
        let Some(i) = self.index(id) else { return };
        if !self.tabs[i].private && !omnibox::is_newtab(&self.tabs[i].url) {
            self.closed_tabs.push(self.tabs[i].url.clone());
        }
        if self.tabs.len() == 1 {
            if !self.tabs[0].private && omnibox::is_newtab(&self.tabs[0].url) {
                self.focus_omnibox();
                return;
            }
            let old = self.tabs.remove(0);
            self.retired_tabs.push(old);
            let _ = self.new_tab(HOME, false);
            return;
        }
        if was_preclosed {
            if i < self.active {
                self.active -= 1;
            }
            let removed = self.tabs.remove(i);
            let _ = removed.webview.set_visible(false);
            self.layout();
            self.sync_ui();
            drop(removed);
            return;
        }
        let next_active = if i < self.active {
            self.active - 1
        } else if i == self.active && self.active >= self.tabs.len() - 1 {
            self.tabs.len() - 2
        } else {
            self.active
        };
        let replacement_idx = if next_active >= i { next_active + 1 } else { next_active };
        if let Some(rep) = self.tabs.get_mut(replacement_idx) {
            rep.revealed = true;
            let _ = rep.webview.set_visible(true);
        }
        let removed = self.tabs.remove(i);
        let _ = removed.webview.set_visible(false);
        self.active = next_active;
        self.show_active();
        drop(removed);
    }

    fn switch_to(&mut self, id: u32) {
        self.hide_omnibox();
        if let Some(i) = self.index(id) {
            if i != self.active {
                self.exit_html_fullscreen_if_needed();
                self.active = i;
                self.tabs[i].revealed = true;
                self.show_active();
            }
        }
    }

    fn show_active(&self) {
        self.layout();
        if let Some(active_tab) = self.tabs.get(self.active) {
            let _ = active_tab.webview.set_visible(true);
            if omnibox::is_newtab(&active_tab.url) {
                self.focus_omnibox();
            } else {
                let _ = active_tab.webview.focus();
            }
        }
        for (i, t) in self.tabs.iter().enumerate() {
            if i != self.active {
                let _ = t.webview.set_visible(false);
            }
        }
        self.sync_ui();
    }

    fn focus_omnibox(&self) {
        let _ = self.chrome.focus();
        let _ = self.chrome.evaluate_script("window.focusUrl&&window.focusUrl()");
    }

    fn eval_active(&self, js: &str) {
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.evaluate_script(js);
        }
    }

    fn set_zoom(&mut self, next_zoom: u32) {
        let z = next_zoom.clamp(25, 300);
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.zoom = z;
            let _ = t.webview.zoom(z as f64 / 100.0);
        }
        self.sync_ui();
        if self.menu_open {
            let hist = self.storage.lock().map(|g| g.list_history(12)).unwrap_or_default();
            let payload = json!({ "zoom": z, "history": hist, "resetSub": false });
            let _ = self.menu_wv.evaluate_script(&format!("window.renderMenu&&window.renderMenu({payload})"));
        }
    }

    fn sync_ui(&self) {
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": t.url,
                    "private": t.private,
                    "loading": t.loading,
                    "can_go_back": t.can_go_back,
                    "can_go_forward": t.can_go_forward,
                })
            })
            .collect();
        let a = self.tabs.get(self.active);
        let cur_url = a.map_or("", |t| t.url.as_str());
        let (bookmarked, bookmarks) = self
            .storage
            .lock()
            .map(|g| (g.is_bookmarked(cur_url), g.list_bookmarks()))
            .unwrap_or((false, Vec::new()));

        let downloads: Vec<_> = self
            .storage
            .lock()
            .map(|g| {
                g.reconcile_download_files();
                g.list_downloads().iter().map(download_to_json).collect()
            })
            .unwrap_or_default();

        let state = json!({
            "tabs": tabs,
            "active": a.map(|t| t.id),
            "url": cur_url,
            "private": a.map_or(false, |t| t.private),
            "loading": a.map_or(false, |t| t.loading),
            "can_go_back": a.map_or(false, |t| t.can_go_back),
            "can_go_forward": a.map_or(false, |t| t.can_go_forward),
            "zoom": a.map_or(100, |t| t.zoom),
            "bookmarked": bookmarked,
            "bookmarks": bookmarks,
            "downloads": downloads,
            "show_bookmarks_bar": self.show_bookmarks_bar(),
            "menu_open": self.menu_open,
            "maximized": self.window.is_maximized(),
            "settings": self.settings,
        });
        let js = format!("window.render&&window.render({state})");
        let _ = self.chrome.evaluate_script(&js);
        if self.settings.vertical_tabs {
            let _ = self.vtabs.evaluate_script(&js);
        }
    }

    fn handle(&mut self, e: UserEvent) {
        match e {
            UserEvent::Ipc(raw) => {
                if let Some(cmd) = parse_ipc_message(&raw) {
                    self.dispatch_command(cmd);
                }
            }
            UserEvent::TrackerBlocked => {
                self.unsaved_blocks += 1;
                self.settings.trackers_blocked += 1;
                if self.unsaved_blocks >= 10 {
                    self.flush_blocked_counter();
                    self.sync_ui();
                }
            }
            UserEvent::CreatePopupWindow { req_id, .. } => {
                // Handled directly inside event_loop.run where EventLoopWindowTarget is available.
                engine::fulfill_pending_popup(req_id, None);
            }
            UserEvent::ClosePopupWindow { popup_id } => {
                self.close_popup_by_id(popup_id);
            }
            UserEvent::PopupTitle { popup_id, title } => {
                if let Some(p) = self.popups.iter().find(|p| p.id == popup_id) {
                    let clean = title.trim();
                    if !clean.is_empty() {
                        p.window.set_title(&format!("{clean} — Nuvora"));
                    }
                }
            }
            UserEvent::OpenPopupTab { opener_id, url, private, trusted } => {
                let allow_trusted = trusted && is_trusted_internal_url(&url);
                let allow_content = !allow_trusted
                    && is_allowed_content_navigation(&url)
                    && url::Url::parse(&url)
                        .map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
                        .unwrap_or(false);
                if !allow_trusted && !allow_content {
                    return;
                }
                if self.settings.adblock_enabled {
                    let opener_url = self
                        .index(opener_id)
                        .map(|i| self.tabs[i].url.as_str())
                        .unwrap_or("");
                    if self.blocker.should_block_popup(&url, opener_url) {
                        self.unsaved_blocks += 1;
                        self.settings.trackers_blocked += 1;
                        self.flush_blocked_counter();
                        self.sync_ui();
                        return;
                    }
                }
                if allow_trusted {
                    let _ = self.new_tab(&url, private);
                } else {
                    let _ = self.new_content_tab(&url, private);
                }
            }
            UserEvent::CosmeticDomScan { id, url, classes, ids } => {
                if self.settings.adblock_enabled {
                    if let Some(i) = self.index(id) {
                        engine::inject_dom_cosmetic_filters(
                            &self.tabs[i].webview,
                            &self.blocker,
                            &url,
                            &classes,
                            &ids,
                        );
                    }
                }
            }
            UserEvent::HistoryState { id, can_go_back, can_go_forward } => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].can_go_back = can_go_back;
                    self.tabs[i].can_go_forward = can_go_forward;
                    if i == self.active {
                        self.sync_ui();
                    }
                }
            }
            UserEvent::HtmlFullscreen { id, fullscreen } => {
                if fullscreen {
                    if self.tabs.get(self.active).map(|t| t.id) == Some(id) {
                        self.hide_menu();
                        self.html_fullscreen_tab = Some(id);
                        self.sync_fullscreen_layout();
                        if let Some(t) = self.tabs.get(self.active) {
                            let _ = t.webview.focus();
                        }
                    }
                } else if self.html_fullscreen_tab == Some(id) {
                    self.html_fullscreen_tab = None;
                    self.sync_fullscreen_layout();
                    if let Some(t) = self.tabs.get(self.active) {
                        let _ = t.webview.focus();
                    }
                }
            }
            UserEvent::EscapeKey => {
                self.hide_menu();
                self.hide_omnibox();
                self.hide_download_popup();
            }
            UserEvent::RevealTab(id) => {
                self.reveal_tab(id);
            }
            UserEvent::LiveSuggestionsReady(q) => {
                if self.omni_open
                    && self.omni_query.trim().eq_ignore_ascii_case(q.trim())
                {
                    self.render_omnibox_popup(false);
                }
            }
            UserEvent::SettingsChanged => {
                self.flush_blocked_counter();
                if let Ok(g) = self.storage.lock() {
                    self.settings = g.load_settings();
                }
                let enabled = self.settings.adblock_enabled;
                self.adblock_enabled.store(enabled, Ordering::Relaxed);
                for t in &self.tabs {
                    engine::set_tab_shields_enabled(&t.webview, enabled);
                    if enabled {
                        engine::inject_cosmetic_filters(&t.webview, &self.blocker, &t.url);
                    }
                }
                self.last_layout.set((0, 0, 0, 0));
                self.layout();
                self.sync_ui();
            }
            UserEvent::Title(id, title) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].title = title;
                    self.sync_ui();
                }
            }
            UserEvent::Loading(id, started, url) => {
                self.flush_blocked_counter();
                let Some(i) = self.index(id) else { return };
                let prev_new = omnibox::is_newtab(&self.tabs[i].url);
                let now_new = omnibox::is_newtab(&url);
                let t = &mut self.tabs[i];
                t.loading = started;
                t.url = url;
                if self.settings.adblock_enabled {
                    engine::inject_cosmetic_filters(&t.webview, &self.blocker, &t.url);
                }
                if !started {
                    if !t.private && t.url.starts_with("http") && !omnibox::is_internal(&t.url) {
                        if let Ok(g) = self.storage.lock() {
                            let _ = g.add_history(&t.url, &t.title);
                        }
                    }
                }
                if i == self.active && prev_new != now_new {
                    self.layout();
                }
                self.sync_ui();
                if !started {
                    self.reveal_tab(id);
                    if let Some(s) = &mut self.smoke {
                        s.tab_loaded = true;
                    }
                    self.maybe_complete_smoke();
                }
            }
            UserEvent::Navigate(id, url) => {
                if let Some(i) = self.index(id) {
                    let _ = self.tabs[i].webview.load_url(&url);
                }
            }
            UserEvent::DownloadStarted {
                id,
                url,
                file_name,
                mime_type,
                bytes_total,
                path,
            } => {
                // WebView2 auto-retries interrupted downloads; treat the next start for a bound
                // retry context as failure of the prior attempt instead of spawning rows forever.
                let mut repeated = None;
                for (idx, c) in self.retry_contexts.iter().enumerate() {
                    let Some(prev_wv_id) = c.download_id else { continue };
                    let prev_db_id = self.active_downloads.get(&prev_wv_id).copied();
                    let prev_url = prev_db_id
                        .and_then(|db_id| {
                            self.storage
                                .lock()
                                .ok()
                                .and_then(|g| g.get_download(db_id))
                        })
                        .map(|d| d.url);
                    if retry_attempt_matches(&c.url, prev_url.as_deref(), &url) {
                        repeated = Some((idx, prev_wv_id, prev_db_id));
                        break;
                    }
                }
                if let Some((idx, prev_wv_id, prev_db_id)) = repeated {
                    if let Some(db_id) = prev_db_id {
                        let current = self
                            .storage
                            .lock()
                            .ok()
                            .and_then(|g| g.get_download(db_id));
                        if let Some(current) = current {
                            if let Ok(g) = self.storage.lock() {
                                let _ = g.update_download(
                                    db_id,
                                    current.bytes_downloaded,
                                    current.bytes_total,
                                    "failed",
                                    &current.path,
                                    "Download interrupted",
                                    None,
                                );
                            }
                        }
                    }
                    self.active_downloads.remove(&prev_wv_id);
                    drop(self.retry_contexts.remove(idx));
                    self.sync_retry_registry();
                    self.sync_ui();
                    return;
                }
                if !self.active_downloads.contains_key(&id) {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    let db_id = self.storage.lock().ok().and_then(|g| {
                        g.insert_download(&url, &file_name, &path, &mime_type, bytes_total, now)
                            .ok()
                    });
                    if let Some(db_id) = db_id {
                        self.active_downloads.insert(id, db_id);
                        self.show_download_toast(db_id, 5);
                    }
                }
                let mut matched = false;
                for c in &mut self.retry_contexts {
                    if c.download_id.is_none() && same_retry_target(&c.url, &url) {
                        c.download_id = Some(id);
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    // Redirects can change the DownloadStarting URL; bind a single pending retry context.
                    let unmatched: Vec<usize> = self
                        .retry_contexts
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.download_id.is_none() && c.created_at.elapsed() < Duration::from_secs(30))
                        .map(|(i, _)| i)
                        .collect();
                    if unmatched.len() == 1 {
                        self.retry_contexts[unmatched[0]].download_id = Some(id);
                    }
                }
                self.sync_ui();
            }
            UserEvent::DownloadUpdated {
                id,
                bytes_received,
                bytes_total,
                status,
                path,
                error,
            } => {
                let mut persisted = false;
                if let Some(db_id) = self.active_downloads.get(&id).copied() {
                    if let Ok(g) = self.storage.lock() {
                        if let Some(current) = g.get_download(db_id) {
                            let mut total = if bytes_total > 0 { bytes_total } else { current.bytes_total };
                            let mut bytes = bytes_received.max(0);
                            let meta_path = if !path.is_empty() { path.as_str() } else { current.path.as_str() };
                            if status == "completed" {
                                if total == 0 && !meta_path.is_empty() {
                                    total = std::fs::metadata(meta_path).map(|m| m.len() as i64).unwrap_or(0);
                                }
                                if bytes == 0 {
                                    bytes = total;
                                }
                            }
                            let completed_at = if status == "completed" {
                                current.completed_at.or_else(|| {
                                    Some(
                                        SystemTime::now()
                                            .duration_since(UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_secs() as i64,
                                    )
                                })
                            } else {
                                current.completed_at
                            };
                            let stored_error = if status == "running" || status == "completed" {
                                ""
                            } else {
                                error.as_str()
                            };
                            let changed = current.bytes_downloaded != bytes
                                || current.bytes_total != total
                                || current.status != status
                                || (!path.is_empty() && current.path != path)
                                || current.error != stored_error
                                || current.completed_at != completed_at;
                            if changed {
                                persisted = g
                                    .update_download(
                                        db_id,
                                        bytes,
                                        total,
                                        status,
                                        &path,
                                        stored_error,
                                        completed_at,
                                    )
                                    .unwrap_or(false);
                            }
                        }
                    }
                }
                let terminal = matches!(status, "completed" | "failed" | "cancelled");
                if terminal {
                    self.retry_contexts.retain(|c| c.download_id != Some(id));
                    self.sync_retry_registry();
                }
                if persisted && (terminal || self.download_ui_at.elapsed() >= Duration::from_millis(120)) {
                    self.download_ui_at = Instant::now();
                    self.sync_ui();
                    if let Some(db_id) = self.active_downloads.get(&id).copied() {
                        if terminal {
                            self.show_download_toast(db_id, 6);
                        } else if self.dl_mode != DownloadPopupMode::Hidden {
                            let mode = self.dl_mode;
                            self.render_download_popup(mode);
                        }
                    }
                }
            }
            UserEvent::HideDownloadToastIfMatch(gen) => {
                if self.dl_mode == DownloadPopupMode::Toast && self.dl_gen == gen {
                    self.hide_download_popup();
                }
            }
            UserEvent::DownloadsChanged => {
                self.sync_ui();
                if self.dl_mode != DownloadPopupMode::Hidden {
                    let mode = self.dl_mode;
                    self.render_download_popup(mode);
                }
            }
            UserEvent::OpenExternalTab { replace_id, url, private } => {
                let safe_external = url::Url::parse(&url)
                    .map(|u| {
                        matches!(u.scheme(), "http" | "https")
                            && u.host_str().is_some()
                            && u.username().is_empty()
                            && u.password().is_none()
                            && !is_privileged_protocol_url(&url)
                    })
                    .unwrap_or(false);
                if safe_external {
                    let replace_trusted = self
                        .index(replace_id)
                        .map(|i| self.tabs[i].trusted)
                        .unwrap_or(false);
                    if replace_trusted {
                        let _ = self.replace_trusted_tab_with_content(replace_id, &url, private);
                    } else {
                        let _ = self.new_content_tab(&url, private);
                    }
                }
            }
            UserEvent::StartDownloadDrag { id } => {
                let record = self.storage.lock().ok().and_then(|g| g.get_download(id));
                let Some(record) = record else { return };
                match downloads::validate_draggable_download(&record.status, Path::new(&record.path)) {
                    Ok(valid_path) => {
                        self.dl_dragging = true;
                        let _ = downloads::start_file_drag(&valid_path);
                        self.dl_dragging = false;
                        self.dl_opened_at = Instant::now();
                    }
                    Err(_) => {
                        if record.status == "completed" {
                            if let Ok(g) = self.storage.lock() {
                                g.mark_download_missing(id);
                            }
                            self.sync_ui();
                        }
                    }
                }
            }
            UserEvent::RetryDownload { id } => {
                self.retry_contexts.retain(|c| {
                    c.download_id.is_some() || c.created_at.elapsed() < Duration::from_secs(30)
                });
                self.sync_retry_registry();
                let record = self.storage.lock().ok().and_then(|g| g.get_download(id));
                let Some(record) = record else { return };
                // The reservation made by the API is consumed here; live contexts take over.
                release_retry_reservation(&record.url);
                if !matches!(record.status.as_str(), "failed" | "cancelled" | "interrupted") {
                    return;
                }
                let Some(url) = parse_safe_http_url(&record.url) else {
                    return;
                };
                if self
                    .retry_contexts
                    .iter()
                    .any(|c| same_retry_target(&c.url, &record.url))
                {
                    return;
                }
                let active_same_url = self
                    .storage
                    .lock()
                    .ok()
                    .map(|g| {
                        g.list_downloads().iter().any(|d| {
                            matches!(d.status.as_str(), "running" | "pending")
                                && same_retry_target(&d.url, &record.url)
                        })
                    })
                    .unwrap_or(false);
                if active_same_url {
                    return;
                }
                if let Ok(webview) = self.start_retry_download(url.as_str()) {
                    self.retry_contexts.push(RetryContext {
                        url: record.url,
                        download_id: None,
                        created_at: Instant::now(),
                        _webview: webview,
                    });
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(30));
                        let _ = proxy.send_event(UserEvent::PruneRetryContexts);
                    });
                }
                self.sync_retry_registry();
                self.sync_ui();
            }
            UserEvent::PruneRetryContexts => {
                self.retry_contexts.retain(|c| {
                    c.download_id.is_some() || c.created_at.elapsed() < Duration::from_secs(30)
                });
                self.sync_retry_registry();
            }
            UserEvent::Exit => {}
        }
    }

    fn sync_retry_registry(&self) {
        set_retry_contexts(self.retry_contexts.iter().map(|c| c.url.clone()).collect());
    }

    fn open_or_focus_internal(&mut self, target_url: &str) {
        if let Some(i) = self.tabs.iter().position(|t| t.url == target_url) {
            self.active = i;
            self.show_active();
            return;
        }
        if let Some(t) = self.tabs.get(self.active) {
            if omnibox::is_newtab(&t.url) {
                let _ = t.webview.load_url(target_url);
                return;
            }
        }
        let _ = self.new_tab(target_url, false);
    }

    fn dispatch_command(&mut self, cmd: UiCommand) {
        match cmd {
            UiCommand::Ready => {
                self.sync_ui();
                if let Some(s) = &mut self.smoke {
                    s.ui_ready = true;
                }
                self.maybe_complete_smoke();
            }
            UiCommand::FocusOmnibox => {
                self.exit_all_fullscreen();
                self.focus_omnibox();
            }
            UiCommand::Window { action } => match action.as_str() {
                "min" => {
                    self.hide_menu();
                    self.window.set_minimized(true);
                }
                "max" => {
                    self.hide_menu();
                    self.window.set_maximized(!self.window.is_maximized());
                    self.sync_ui();
                }
                "close" => {
                    let _ = self.proxy.send_event(UserEvent::Exit);
                }
                "drag" => {
                    self.hide_menu();
                    let _ = self.window.drag_window();
                }
                "resize_n" => {
                    self.hide_menu();
                    let _ = self.window.drag_resize_window(ResizeDirection::North);
                }
                "resize_nw" => {
                    self.hide_menu();
                    let _ = self.window.drag_resize_window(ResizeDirection::NorthWest);
                }
                "resize_ne" => {
                    self.hide_menu();
                    let _ = self.window.drag_resize_window(ResizeDirection::NorthEast);
                }
                _ => {}
            },
            UiCommand::Menu { action } => match action.as_str() {
                "toggle" => self.open_menu(),
                "close" => {
                    self.hide_menu();
                    self.hide_omnibox();
                }
                "expand" => self.position_menu(true),
                "collapse" => self.position_menu(false),
                _ => {}
            },
            UiCommand::Navigate { input } => {
                self.hide_omnibox();
                let url = omnibox::resolve_with_engine(&input, &self.settings.search_engine);
                self.navigate_active_to(&url);
            }
            UiCommand::OmniboxUpdate { query, x, y, width } => {
                self.update_omnibox(query, x as f64, y as f64, width as f64);
            }
            UiCommand::OmniboxClose => {
                self.hide_omnibox();
            }
            UiCommand::OmniboxMove { delta } => {
                self.move_omnibox_selection(delta);
            }
            UiCommand::OmniboxPick { index } => {
                self.execute_omnibox_choice(index);
            }
            UiCommand::OmniboxAccept { fallback } => {
                if self.omni_open {
                    let idx = self.omni_selected.max(0) as usize;
                    if idx < self.omni_items.len() {
                        self.execute_omnibox_choice(idx);
                        return;
                    }
                }
                self.hide_omnibox();
                let url = omnibox::resolve_with_engine(&fallback, &self.settings.search_engine);
                self.navigate_active_to(&url);
            }
            UiCommand::Home => {
                self.exit_all_fullscreen();
                self.open_or_focus_internal(HOME);
            }
            UiCommand::Back => {
                if let Some(t) = self.tabs.get(self.active) {
                    engine::go_back(&t.webview);
                }
            }
            UiCommand::Forward => {
                if let Some(t) = self.tabs.get(self.active) {
                    engine::go_forward(&t.webview);
                }
            }
            UiCommand::Reload => {
                if let Some(t) = self.tabs.get(self.active) {
                    engine::reload(&t.webview);
                }
            }
            UiCommand::Stop => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    engine::stop(&t.webview);
                    t.loading = false;
                }
                self.sync_ui();
            }
            UiCommand::NewTab { private } => {
                self.exit_all_fullscreen();
                let _ = self.new_tab(HOME, private);
            }
            UiCommand::PreCloseTab { id } => self.preclose_tab(id),
            UiCommand::CloseTab { id } => self.close_tab(id),
            UiCommand::KeyCloseActive => {
                if let Some(t) = self.tabs.get(self.active) {
                    let tid = t.id;
                    if self.settings.vertical_tabs || self.tabs.len() <= 1 {
                        self.close_tab(tid);
                    } else {
                        let _ = self.chrome.evaluate_script(&format!("window.animateClose&&window.animateClose({tid})"));
                    }
                }
            }
            UiCommand::SwitchTab { id } => self.switch_to(id),
            UiCommand::CycleTab { delta } => {
                if self.tabs.is_empty() {
                    return;
                }
                self.exit_html_fullscreen_if_needed();
                let len = self.tabs.len();
                self.active = if delta >= 0 {
                    (self.active + 1) % len
                } else if self.active == 0 {
                    len - 1
                } else {
                    self.active - 1
                };
                self.show_active();
            }
            UiCommand::SelectTabIndex { index } => {
                if self.tabs.is_empty() || index == 0 {
                    return;
                }
                self.exit_html_fullscreen_if_needed();
                let target = if index >= 9 {
                    self.tabs.len() - 1
                } else {
                    (index - 1).min(self.tabs.len() - 1)
                };
                self.active = target;
                self.show_active();
            }
            UiCommand::ReopenClosed => {
                if let Some(last_url) = self.closed_tabs.pop() {
                    let _ = self.new_tab(&last_url, false);
                }
            }
            UiCommand::OpenInternal { page } => {
                self.exit_all_fullscreen();
                match page.as_str() {
                    "settings" => self.open_or_focus_internal(SETTINGS_URL),
                    "history" => self.open_or_focus_internal(HISTORY_URL),
                    "bookmarks" => self.open_or_focus_internal(BOOKMARKS_URL),
                    "downloads" => self.open_or_focus_internal(DOWNLOADS_URL),
                    _ => {}
                }
            }
            UiCommand::ToggleBookmark => {
                if let Some(t) = self.tabs.get(self.active) {
                    if !omnibox::is_internal(&t.url) {
                        if let Ok(g) = self.storage.lock() {
                            g.toggle_bookmark(&t.url, &t.title);
                        }
                    }
                }
                self.layout();
                self.sync_ui();
            }
            UiCommand::DeleteBookmark { id } => {
                if let Ok(g) = self.storage.lock() {
                    g.delete_bookmark(id);
                }
                self.layout();
                self.sync_ui();
            }
            UiCommand::ToggleBookmarksBar => {
                self.settings.bookmarks_bar = if self.show_bookmarks_bar() { "never".into() } else { "always".into() };
                if let Ok(g) = self.storage.lock() {
                    let _ = g.save_settings(&self.settings);
                }
                self.last_layout.set((0, 0, 0, 0));
                self.layout();
                self.sync_ui();
            }
            UiCommand::Zoom { action } => {
                const STEPS: &[u32] = &[25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
                let cur = self.tabs.get(self.active).map_or(100, |t| t.zoom);
                match action.as_str() {
                    "in" => {
                        let next = STEPS.iter().copied().find(|&s| s > cur).unwrap_or(300);
                        self.set_zoom(next);
                    }
                    "out" => {
                        let next = STEPS.iter().rev().copied().find(|&s| s < cur).unwrap_or(25);
                        self.set_zoom(next);
                    }
                    "reset" => self.set_zoom(100),
                    _ => {}
                }
            }
            UiCommand::Fullscreen => {
                self.hide_menu();
                if self.is_fullscreen() || self.window.fullscreen().is_some() {
                    self.exit_all_fullscreen();
                    if let Some(t) = self.tabs.get(self.active) {
                        if !omnibox::is_newtab(&t.url) {
                            let _ = t.webview.focus();
                        }
                    }
                } else {
                    self.f11_fullscreen = true;
                    self.sync_fullscreen_layout();
                    if let Some(t) = self.tabs.get(self.active) {
                        let _ = t.webview.focus();
                    }
                }
            }
            UiCommand::DevTools => {
                self.hide_menu();
                if let Some(t) = self.tabs.get(self.active) {
                    engine::open_devtools(&t.webview);
                }
            }
            UiCommand::NewWindow => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            UiCommand::Downloads => {
                self.hide_download_popup();
                self.exit_all_fullscreen();
                self.open_or_focus_internal(DOWNLOADS_URL);
            }
            UiCommand::DownloadPopup { action, x, y, width: _ } => {
                if let (Some(ax), Some(ay)) = (x, y) {
                    if ax > 0 && ay > 0 {
                        self.dl_anchor = (ax as f64, ay as f64);
                        self.dl_anchor_set = true;
                    }
                }
                match action.as_str() {
                    "anchor" => {
                        // Track live button coordinates without opening any popup.
                    }
                    "toast_pause" => {
                        if self.dl_mode == DownloadPopupMode::Toast {
                            self.dl_gen += 1;
                        }
                    }
                    "toast_resume" => {
                        if self.dl_mode == DownloadPopupMode::Toast {
                            self.dl_gen += 1;
                            let gen = self.dl_gen;
                            let p_hide = self.proxy.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(2500));
                                let _ = p_hide.send_event(UserEvent::HideDownloadToastIfMatch(gen));
                            });
                        }
                    }
                    "toggle" => {
                        self.hide_menu();
                        self.hide_omnibox();
                        if self.dl_mode == DownloadPopupMode::Click {
                            self.hide_download_popup();
                        } else if self.dl_closed_at.elapsed() >= Duration::from_millis(240) {
                            self.dl_gen += 1;
                            self.render_download_popup(DownloadPopupMode::Click);
                        }
                    }
                    "close" => {
                        self.hide_download_popup();
                    }
                    _ => {}
                }
            }
            UiCommand::ClearData => {
                if let Ok(g) = self.storage.lock() {
                    g.clear_history();
                }
                self.open_or_focus_internal(HISTORY_URL);
            }
            UiCommand::Print => self.eval_active("window.print()"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wry::http::{HeaderValue, Request};

    fn test_auth() -> ApiAuth {
        ApiAuth::new("test-api-token", None)
    }

    fn test_sink() -> EventSink {
        EventSink(Arc::new(|_| {}))
    }

    fn request(method: &str, uri: &str, body: &str) -> Request<Vec<u8>> {
        Request::builder()
            .method(method)
            .uri(uri)
            .body(body.as_bytes().to_vec())
            .unwrap()
    }

    fn with_token(mut req: Request<Vec<u8>>, token: &str) -> Request<Vec<u8>> {
        req.headers_mut()
            .insert(API_TOKEN_HEADER, HeaderValue::from_str(token).unwrap());
        req
    }

    fn with_origin(mut req: Request<Vec<u8>>, origin: &str) -> Request<Vec<u8>> {
        req.headers_mut()
            .insert("origin", HeaderValue::from_str(origin).unwrap());
        req
    }

    fn call(
        auth: &ApiAuth,
        req: Request<Vec<u8>>,
        storage: &Arc<Mutex<Storage>>,
        cache: &Arc<SuggestCache>,
        sink: &EventSink,
    ) -> ProtocolResponse {
        build_trusted_ui_protocol_response(req, storage, cache, sink, auth)
    }

    fn json_body(resp: &ProtocolResponse) -> serde_json::Value {
        serde_json::from_slice(resp.body()).unwrap()
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nuvora_protocol_{tag}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn add_completed_download(storage: &Storage, path: &Path) -> i64 {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download.bin".to_string());
        let path_str = path.to_string_lossy().into_owned();
        let id = storage
            .insert_download(
                "https://example.com/download",
                &file_name,
                &path_str,
                "application/octet-stream",
                4,
                1_700_000_000,
            )
            .unwrap();
        assert!(storage
            .update_download(id, 4, 4, "completed", &path_str, "", Some(1_700_000_001))
            .unwrap());
        id
    }

    #[test]
    fn api_requires_token_and_never_echoes_it() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        let missing = call(
            &auth,
            request("GET", "/api/settings", ""),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(missing.status(), 401);
        assert_eq!(json_body(&missing)["ok"], false);
        assert!(missing.headers().get("access-control-allow-origin").is_none());

        let wrong = call(
            &auth,
            with_token(request("GET", "/api/settings", ""), "wrong-token"),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(wrong.status(), 401);

        let unauthed_post = call(
            &auth,
            with_origin(
                request("POST", "/api/settings", "{}"),
                INTERNAL_UI_ORIGIN,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(unauthed_post.status(), 401);

        let trusted = call(
            &auth,
            with_token(
                request("GET", "/api/settings", ""),
                "test-api-token",
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(trusted.status(), 200);
        assert!(trusted.headers().get("access-control-allow-origin").is_none());
        let body = String::from_utf8_lossy(trusted.body());
        assert!(body.contains("profile_name"));
        assert!(!body.contains("test-api-token"));
    }

    #[test]
    fn api_rejects_cross_origin_missing_or_malformed_origins() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        let untrusted_cases = [
            ("https://evil.example", "POST"),
            ("http://brows.internal.evil.example", "POST"),
            ("http://brows.internal/forged", "POST"),
            ("not-a-url", "POST"),
            ("null", "POST"),
            ("https://evil.example", "GET"),
        ];
        for (origin, method) in untrusted_cases {
            let req = with_origin(
                with_token(
                    request(method, "/api/settings", "{}"),
                    "test-api-token",
                ),
                origin,
            );
            let resp = call(&auth, req, &storage, &cache, &sink);
            assert_eq!(resp.status(), 403, "origin={origin} method={method}");
            assert!(
                resp.headers().get("access-control-allow-origin").is_none(),
                "rejected response must not advertise CORS for origin={origin}"
            );
        }

        let missing_origin = with_token(
            request("POST", "/api/settings", "{}"),
            "test-api-token",
        );
        let resp = call(&auth, missing_origin, &storage, &cache, &sink);
        assert_eq!(resp.status(), 403);
        assert_eq!(json_body(&resp)["ok"], false);
    }

    #[test]
    fn trusted_ui_can_read_write_and_receives_injected_token() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        let mut cfg = storage.lock().unwrap().load_settings();
        cfg.profile_name = "Trusted UI".to_string();
        let payload = serde_json::to_string(&cfg).unwrap();
        let req = with_origin(
            with_token(
                request("POST", "/api/settings", &payload),
                "test-api-token",
            ),
            INTERNAL_UI_ORIGIN,
        );
        let resp = call(&auth, req, &storage, &cache, &sink);
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .unwrap()
                .to_str()
                .unwrap(),
            INTERNAL_UI_ORIGIN
        );
        assert_ne!(
            resp.headers()
                .get("access-control-allow-origin")
                .unwrap()
                .to_str()
                .unwrap(),
            "*"
        );
        assert_eq!(
            storage.lock().unwrap().load_settings().profile_name,
            "Trusted UI"
        );

        let html = call(
            &auth,
            request("GET", "/newtab", ""),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(html.status(), 200);
        assert_eq!(
            html.headers()
                .get("x-frame-options")
                .unwrap()
                .to_str()
                .unwrap(),
            "SAMEORIGIN"
        );
        assert!(html.headers().get("access-control-allow-origin").is_none());
        let body = String::from_utf8_lossy(html.body());
        assert!(body.contains("window.__NUVORA_API_TOKEN=\"test-api-token\""));
    }

    #[test]
    fn dev_origin_is_explicitly_trusted_without_wildcard_cors() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = ApiAuth::new("test-api-token", Some("http://localhost:5173".to_string()));

        let mut cfg = storage.lock().unwrap().load_settings();
        cfg.profile_name = "Dev UI".to_string();
        let payload = serde_json::to_string(&cfg).unwrap();
        let req = with_origin(
            with_token(
                request("POST", "/api/settings", &payload),
                "test-api-token",
            ),
            "http://localhost:5173",
        );
        let resp = call(&auth, req, &storage, &cache, &sink);
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .unwrap()
                .to_str()
                .unwrap(),
            "http://localhost:5173"
        );
        assert_eq!(storage.lock().unwrap().load_settings().profile_name, "Dev UI");

        let preflight = call(
            &auth,
            with_origin(
                request("OPTIONS", "/api/settings", ""),
                "http://localhost:5173",
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(preflight.status(), 204);
        assert_eq!(
            preflight
                .headers()
                .get("access-control-allow-origin")
                .unwrap()
                .to_str()
                .unwrap(),
            "http://localhost:5173"
        );
        assert!(preflight
            .headers()
            .get("access-control-allow-headers")
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase()
            .contains("x-nuvora-api-token"));

        let bad_preflight = call(
            &auth,
            with_origin(
                request("OPTIONS", "/api/settings", ""),
                "https://evil.example",
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(bad_preflight.status(), 403);
        assert!(bad_preflight
            .headers()
            .get("access-control-allow-origin")
            .is_none());
    }

    #[test]
    fn remote_pages_cannot_invoke_privileged_download_actions() {
        let dir = temp_dir("remote");
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, b"keep").unwrap();
        let missing = dir.join("not-there.lnk");
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let (id, missing_id) = {
            let g = storage.lock().unwrap();
            (
                add_completed_download(&g, &victim),
                add_completed_download(&g, &missing),
            )
        };
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();
        let remote = "https://evil.example";

        let delete_body = serde_json::json!({"id": id, "confirm": true}).to_string();
        let no_token = call(
            &auth,
            with_origin(
                request("POST", "/api/downloads/delete-file", &delete_body),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(no_token.status(), 401);
        assert!(victim.exists());
        assert!(storage.lock().unwrap().get_download(id).is_some());

        let leaked_token = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/delete-file", &delete_body),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(leaked_token.status(), 403);
        assert!(victim.exists());
        assert!(storage.lock().unwrap().get_download(id).is_some());

        let open_body = serde_json::json!({"id": missing_id, "confirm": true}).to_string();
        let open_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/open-file", &open_body),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(open_resp.status(), 403);

        let original_dir = storage.lock().unwrap().load_settings().download_dir;
        let location_body = serde_json::json!({"path": "C:\\NuvoraEvil"}).to_string();
        let location_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/location", &location_body),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(location_resp.status(), 403);
        assert_eq!(
            storage.lock().unwrap().load_settings().download_dir,
            original_dir
        );

        let remove_body = serde_json::json!({"id": id}).to_string();
        let remove_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/remove", &remove_body),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(remove_resp.status(), 403);
        assert!(storage.lock().unwrap().get_download(id).is_some());

        let clear_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/clear", "{}"),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(clear_resp.status(), 403);
        assert!(storage.lock().unwrap().get_download(id).is_some());

        let read_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("GET", "/api/downloads", ""),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(read_resp.status(), 403);

        // Remote origins must not initiate native file drag-and-drop either.
        let drag_resp = call(
            &auth,
            with_origin(
                with_token(
                    request("POST", "/api/downloads/drag", &format!(r#"{{"id":{id}}}"#)),
                    "test-api-token",
                ),
                remote,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(drag_resp.status(), 403);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn executable_and_shell_action_downloads_require_confirmation() {
        let dir = temp_dir("executables");
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        for ext in downloads::EXECUTABLE_EXTENSIONS {
            let file = dir.join(format!("sample.{ext}"));
            std::fs::write(&file, b"test").unwrap();
            let id = {
                let g = storage.lock().unwrap();
                add_completed_download(&g, &file)
            };
            let body = serde_json::json!({"id": id, "confirm": false}).to_string();
            let mut req = request("POST", "/api/downloads/open-file", &body);
            req.headers_mut().insert(
                "content-type",
                HeaderValue::from_static("application/json"),
            );
            let req = with_origin(with_token(req, "test-api-token"), INTERNAL_UI_ORIGIN);
            let resp = call(&auth, req, &storage, &cache, &sink);
            assert_eq!(resp.status(), 200, "extension .{ext}");
            let val = json_body(&resp);
            assert_eq!(val["ok"], false, "extension .{ext} must not open");
            assert!(
                val["error"]
                    .as_str()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains("confirmation"),
                "extension .{ext} must return a confirmation error: {val}"
            );
            assert!(file.exists());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trusted_ui_receives_token_but_content_tabs_never_do() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();
        let token = "test-api-token";

        for path in TRUSTED_INTERNAL_PATHS {
            let trusted = call(
                &auth,
                request("GET", path, ""),
                &storage,
                &cache,
                &sink,
            );
            assert_eq!(trusted.status(), 200, "trusted path {path}");
            let html = String::from_utf8_lossy(trusted.body());
            assert!(
                html.contains("window.__NUVORA_API_TOKEN=\"test-api-token\""),
                "trusted path {path} must receive the token"
            );
            assert_eq!(
                trusted.headers().get("cache-control").unwrap(),
                "no-store",
                "token-bearing HTML on {path} must not be cached"
            );
            assert!(trusted.headers().get("content-security-policy").is_some());

            let content = build_content_protocol_response(request("GET", path, ""));
            let content_body = String::from_utf8_lossy(content.body());
            assert!(
                !content_body.contains(token),
                "content tab protocol must never serve the API token for {path}"
            );
            assert!(
                !content_body.contains("__NUVORA_API_TOKEN"),
                "content tab protocol must not inject the token script for {path}"
            );
        }

        for (path, expected_status) in [
            ("/settings", 200),
            ("/history", 200),
            ("/newtab", 200),
            ("/", 200),
            ("/arbitrary", 404),
            ("/settings/extra", 404),
            ("/brows.internal.evil", 404),
            ("/api/settings", 403),
        ] {
            let resp = build_content_protocol_response(request("GET", path, ""));
            assert_eq!(resp.status().as_u16(), expected_status, "content path {path}");
            let body = String::from_utf8_lossy(resp.body());
            assert!(!body.contains(token), "content path {path} leaked token");
            assert!(!body.contains("__NUVORA_API_TOKEN"), "content path {path} leaked token script");
            assert_eq!(resp.headers().get("cache-control").unwrap(), "no-store");
        }

        for path in ["/arbitrary", "/settings/extra", "/api/settings"] {
            let trusted = call(&auth, request("GET", path, ""), &storage, &cache, &sink);
            let body = String::from_utf8_lossy(trusted.body());
            assert!(!body.contains("__NUVORA_API_TOKEN"), "trusted {path} must not inject token");
        }
    }

    #[test]
    fn token_html_sets_restrictive_csp_nonce_and_no_store_headers() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        let resp = call(
            &auth,
            request("GET", "/settings", ""),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(resp.status(), 200);
        let csp = resp
            .headers()
            .get("content-security-policy")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("script-src 'self' 'nonce-"));
        assert!(csp.contains("style-src 'self' 'unsafe-inline'"));
        assert!(csp.contains("object-src 'none'"));
        assert!(csp.contains("base-uri 'none'"));
        assert!(csp.contains("frame-ancestors 'self'"));
        assert!(csp.contains("frame-src 'none'"));
        assert!(csp.contains("form-action 'self'"));

        let marker = "script-src 'self' 'nonce-";
        let start = csp.find(marker).unwrap() + marker.len();
        let end = csp[start..].find('\'').unwrap() + start;
        let nonce = &csp[start..end];
        assert_eq!(nonce.len(), 32);
        assert!(nonce.bytes().all(|b| b.is_ascii_hexdigit()));

        let body = String::from_utf8_lossy(resp.body());
        assert!(body.contains(&format!(
            "<script nonce=\"{nonce}\">window.__NUVORA_API_TOKEN=\"test-api-token\";</script>"
        )));
        assert_eq!(resp.headers().get("cache-control").unwrap(), "no-store");
        assert_eq!(resp.headers().get("pragma").unwrap(), "no-cache");
        assert_eq!(resp.headers().get("x-content-type-options").unwrap(), "nosniff");
        assert_eq!(resp.headers().get("x-frame-options").unwrap(), "SAMEORIGIN");
        assert_eq!(resp.headers().get("referrer-policy").unwrap(), "no-referrer");
    }

    #[test]
    fn sensitive_api_responses_disable_caching() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();
        let payload = serde_json::to_string(&storage.lock().unwrap().load_settings()).unwrap();

        let get = call(
            &auth,
            with_token(
                request("GET", "/api/settings", ""),
                "test-api-token",
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(get.status(), 200);
        assert_eq!(get.headers().get("cache-control").unwrap(), "no-store");

        let post = call(
            &auth,
            with_origin(
                with_token(request("POST", "/api/settings", &payload), "test-api-token"),
                INTERNAL_UI_ORIGIN,
            ),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(post.status(), 200);
        assert_eq!(post.headers().get("cache-control").unwrap(), "no-store");

        let denied = call(
            &auth,
            request("GET", "/api/settings", ""),
            &storage,
            &cache,
            &sink,
        );
        assert_eq!(denied.status(), 401);
        assert_eq!(denied.headers().get("cache-control").unwrap(), "no-store");
    }

    #[test]
    fn csprng_tokens_are_prefixed_hex_and_independent() {
        let api_a = generate_api_token().unwrap();
        let api_b = generate_api_token().unwrap();
        let ipc_a = generate_ipc_secret().unwrap();
        let ipc_b = generate_ipc_secret().unwrap();

        let hex_ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
        assert!(api_a.starts_with("nv_api_"));
        assert_eq!(api_a.len(), "nv_api_".len() + 64);
        assert!(hex_ok(&api_a["nv_api_".len()..]));
        assert!(api_b.starts_with("nv_api_"));
        assert!(hex_ok(&api_b["nv_api_".len()..]));

        assert!(ipc_a.starts_with("nv_"));
        assert_eq!(ipc_a.len(), "nv_".len() + 64);
        assert!(hex_ok(&ipc_a["nv_".len()..]));
        assert!(ipc_b.starts_with("nv_"));
        assert!(hex_ok(&ipc_b["nv_".len()..]));

        assert_ne!(api_a, api_b);
        assert_ne!(ipc_a, ipc_b);
        assert_ne!(api_a, ipc_a);
        assert_ne!(api_b, ipc_b);
        assert_ne!(api_a, ipc_b);

        let mut req = with_token(
            request("GET", "/api/settings", ""),
            &api_a,
        );
        assert!(constant_time_eq(api_a.as_bytes(), api_a.as_bytes()));
        assert!(!constant_time_eq(api_a.as_bytes(), api_b.as_bytes()));
        req.headers_mut().insert(
            API_TOKEN_HEADER,
            HeaderValue::from_str(&api_b).unwrap(),
        );
        let auth = ApiAuth::new(&api_a, None);
        assert!(!auth.token_matches(&req));
    }

    #[test]
    fn ui_token_init_script_is_scoped_to_trusted_top_level_origins() {
        let auth = ApiAuth::new("secret-token", Some("http://localhost:5173".to_string()));
        let script = build_ui_token_script("secret-token", &auth);
        assert!(script.contains("window.top!==window"));
        assert!(script.contains("allowed.indexOf(window.location.origin)===-1"));
        assert!(script.contains("window.__NUVORA_API_TOKEN=\"secret-token\""));
        assert!(script.contains("\"http://brows.internal\""));
        assert!(script.contains("\"http://localhost:5173\""));
        assert!(!script.contains("evil.example"));
    }

    #[test]
    fn ui_surface_navigation_rejects_untrusted_or_lookalike_urls() {
        let auth = ApiAuth::new("test-api-token", Some("http://localhost:5173".to_string()));
        for allowed in [
            "http://brows.internal/",
            "http://brows.internal/newtab",
            "http://brows.internal/settings",
            "http://brows.internal/history",
            "http://brows.internal/downloads",
            "http://brows.internal/chrome?surface=chrome",
            "http://localhost:5173/?surface=chrome",
        ] {
            assert!(is_allowed_ui_surface_navigation(allowed, &auth), "allowed: {allowed}");
        }
        for denied in [
            "http://brows.internal.evil.example/settings",
            "http://brows.internal@evil.example/settings",
            "http://user@brows.internal/settings",
            "http://brows.internal:8080/settings",
            "https://brows.internal/settings",
            "http://brows.internal/arbitrary",
            "http://brows.internal/settings/extra",
            "http://localhost:5173.evil.example/",
            "http://localhost:5173@evil.example/",
            "https://evil.example/",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(!is_allowed_ui_surface_navigation(denied, &auth), "denied: {denied}");
        }
    }

    #[test]
    fn content_navigation_allows_only_http_and_https() {
        for blocked in [
            "http://brows.internal/newtab",
            "http://brows.internal/settings",
            "http://brows.internal:80/",
            "http://brows.internal.evil.example/newtab",
            "http://brows.newtab",
            "brows://settings",
            "nuvora://history",
            "chrome://settings",
            "https://brows.evil.example/",
            "file:///C:/Windows/win.ini",
            "data:text/html,<script>alert(1)</script>",
            "blob:https://example.com/8f5a",
            "javascript:alert(1)",
            "about:blank",
            "vbscript:msgbox(1)",
            "https://user:pass@example.com/file.bin",
            "https://user@example.com/file.bin",
            "https://@example.com/file.bin",
            "https://example.com/file name.bin",
            "//example.com/no-scheme",
        ] {
            assert!(!is_allowed_content_navigation(blocked), "blocked: {blocked}");
        }
        for allowed in [
            "https://example.com/",
            "http://example.com/path?q=1",
            "https://example.com/download%20file.bin",
        ] {
            assert!(is_allowed_content_navigation(allowed), "allowed: {allowed}");
        }
        assert!(is_trusted_internal_url("http://brows.internal/newtab"));
        assert!(is_trusted_internal_url("http://brows.internal/settings"));
        assert!(is_trusted_internal_url("http://brows.internal/history"));
        assert!(!is_trusted_internal_url("http://brows.internal.evil/newtab"));
        assert!(!is_trusted_internal_url("http://brows.internal/arbitrary"));
        assert!(!is_trusted_internal_url("http://brows.internal:8080/settings"));
        assert!(!is_trusted_internal_url("https://brows.internal/settings"));
        assert!(!is_trusted_internal_url("http://user@brows.internal/settings"));
    }

    #[test]
    fn retry_attempt_matches_redirected_previous_attempt() {
        assert!(retry_attempt_matches(
            "https://example.com/start.bin",
            None,
            "https://example.com/start.bin"
        ));
        assert!(retry_attempt_matches(
            "https://example.com/start.bin",
            Some("https://cdn.example/final.bin"),
            "https://cdn.example/final.bin"
        ));
        assert!(!retry_attempt_matches(
            "https://example.com/a.bin",
            Some("https://cdn.example/a.bin"),
            "https://example.com/b.bin"
        ));
    }

    #[test]
    fn retry_url_validation_rejects_credentials_and_non_http_schemes() {
        for rejected in [
            "",
            " https://example.com/file.bin",
            "https://example.com/file.bin ",
            "https://example.com/file name.bin",
            "https://user:pass@example.com/file.bin",
            "https://user@example.com/file.bin",
            "https://@example.com/file.bin",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,hello",
            "blob:https://example.com/id",
            "ftp://example.com/file.bin",
            "//example.com/file.bin",
        ] {
            assert!(parse_safe_http_url(rejected).is_none(), "rejected: {rejected}");
        }
        assert!(parse_safe_http_url("https://example.com/file.bin").is_some());
        assert!(parse_safe_http_url("http://example.com/a%20b.bin?x=1").is_some());
    }

    #[test]
    fn download_retry_rejects_active_duplicates_and_unsafe_urls() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();
        let now = 1_700_000_000;

        let make_failed = |g: &Storage, url: &str| {
            let id = g
                .insert_download(url, "file.bin", "", "", 0, now)
                .unwrap();
            assert!(g
                .update_download(id, 0, 0, "failed", "", "Network error", None)
                .unwrap());
            id
        };

        let credential_id;
        let duplicate_id;
        let valid_id;
        {
            let g = storage.lock().unwrap();
            credential_id = make_failed(&g, "https://user:pass@example.com/file.bin");
            duplicate_id = make_failed(&g, "https://example.com/same.bin");
            g.insert_download(
                "https://example.com/same.bin",
                "same.bin",
                "",
                "",
                0,
                now + 1,
            )
            .unwrap();
            valid_id = make_failed(&g, "https://example.com/ok.bin");
        }

        let retry = |id: i64| {
            let body = serde_json::json!({ "id": id }).to_string();
            let req = with_origin(
                with_token(
                    request("POST", "/api/downloads/retry", &body),
                    "test-api-token",
                ),
                INTERNAL_UI_ORIGIN,
            );
            call(&auth, req, &storage, &cache, &sink)
        };

        let credential_resp = retry(credential_id);
        assert_eq!(credential_resp.status(), 200);
        assert_eq!(json_body(&credential_resp)["ok"], false);

        let duplicate_resp = retry(duplicate_id);
        assert_eq!(duplicate_resp.status(), 200);
        assert_eq!(json_body(&duplicate_resp)["ok"], false);
        assert!(json_body(&duplicate_resp)["error"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("progress"));

        let valid_resp = retry(valid_id);
        assert_eq!(valid_resp.status(), 200);
        assert_eq!(json_body(&valid_resp)["ok"], true);
    }

    #[test]
    fn duplicate_retry_is_rejected_without_second_event() {
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();
        let now = 1_700_000_000;
        let (a, b, c) = {
            let g = storage.lock().unwrap();
            let mut mk = |url: &str, t: i64| {
                let id = g.insert_download(url, "f.bin", "", "", 0, t).unwrap();
                assert!(g.update_download(id, 0, 0, "failed", "", "err", None).unwrap());
                id
            };
            (
                mk("https://dup-retry.example/a.bin", now),
                mk("https://dup-retry.example/a.bin", now + 1),
                mk("https://redirect-retry.example/start.bin", now + 2),
            )
        };
        let retry = |id: i64| {
            let body = serde_json::json!({ "id": id }).to_string();
            let req = with_origin(
                with_token(request("POST", "/api/downloads/retry", &body), "test-api-token"),
                INTERNAL_UI_ORIGIN,
            );
            json_body(&call(&auth, req, &storage, &cache, &sink))
        };
        assert_eq!(retry(a)["ok"], true);
        // Same id and a different failed row for the same target are both duplicates.
        let again = retry(a);
        assert_eq!(again["ok"], false);
        assert!(again["error"].as_str().unwrap().contains("progress"));
        assert_eq!(retry(b)["ok"], false);

        // A live retry context whose download was redirected (history row URL differs
        // from the original target) must still count as active.
        set_retry_contexts(vec!["https://redirect-retry.example/start.bin".to_string()]);
        {
            let g = storage.lock().unwrap();
            let id = g
                .insert_download("https://cdn.redirect-retry.example/final.bin", "f.bin", "", "", 0, now + 3)
                .unwrap();
            assert_eq!(g.get_download(id).unwrap().status, "running");
        }
        let redirected = retry(c);
        assert_eq!(redirected["ok"], false);
        assert!(redirected["error"].as_str().unwrap().contains("progress"));
        set_retry_contexts(Vec::new());
        // No history rows were created by rejected retries.
        assert_eq!(storage.lock().unwrap().list_downloads().len(), 4);
    }

    #[test]
    fn retry_registry_reserves_once_and_releases() {
        assert!(reserve_retry("https://registry-test.example/x.bin"));
        assert!(!reserve_retry("https://registry-test.example/x.bin"));
        release_retry_reservation("https://registry-test.example/x.bin");
        assert!(reserve_retry("https://registry-test.example/x.bin"));
        release_retry_reservation("https://registry-test.example/x.bin");
    }

    #[test]
    fn active_downloads_cannot_be_removed_from_history() {
        let dir = temp_dir("active-remove");
        let file = dir.join("finished.bin");
        std::fs::write(&file, b"done").unwrap();
        let storage = Arc::new(Mutex::new(Storage::in_memory().unwrap()));
        let cache = SuggestCache::new();
        let sink = test_sink();
        let auth = test_auth();

        let (running_id, pending_id, completed_id) = {
            let g = storage.lock().unwrap();
            let running = g
                .insert_download(
                    "https://example.com/r.bin",
                    "r.bin",
                    "",
                    "application/octet-stream",
                    100,
                    100,
                )
                .unwrap();
            let pending = g
                .insert_download(
                    "https://example.com/p.bin",
                    "p.bin",
                    "",
                    "application/octet-stream",
                    100,
                    101,
                )
                .unwrap();
            assert!(g
                .update_download(pending, 0, 100, "pending", "", "", None)
                .unwrap());
            let completed = add_completed_download(&g, &file);
            (running, pending, completed)
        };

        for id in [running_id, pending_id] {
            let body = serde_json::json!({"id": id}).to_string();
            let req = with_origin(
                with_token(request("POST", "/api/downloads/remove", &body), "test-api-token"),
                INTERNAL_UI_ORIGIN,
            );
            let resp = call(&auth, req, &storage, &cache, &sink);
            assert_eq!(resp.status(), 200);
            assert_eq!(json_body(&resp)["ok"], false);
            let g = storage.lock().unwrap();
            assert!(g.get_download(id).is_some());
            assert!(
                !g.delete_download(id),
                "storage layer must also refuse active removal"
            );
            assert!(g.get_download(id).is_some());
        }

        let body = serde_json::json!({"id": completed_id}).to_string();
        let req = with_origin(
            with_token(request("POST", "/api/downloads/remove", &body), "test-api-token"),
            INTERNAL_UI_ORIGIN,
        );
        let resp = call(&auth, req, &storage, &cache, &sink);
        assert_eq!(resp.status(), 200);
        assert_eq!(json_body(&resp)["ok"], true);
        assert!(storage.lock().unwrap().get_download(completed_id).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
