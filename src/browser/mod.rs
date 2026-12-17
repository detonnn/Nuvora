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
    privacy,
    storage::{AppSettings, Storage},
};
use ipc::{parse_ipc_message, UiCommand};
use omnibox::{BOOKMARKS_URL, DOWNLOADS_URL, HISTORY_URL, HOME, SETTINGS_URL};
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tabs::Tab;
use tao::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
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
    OpenPopupTab { opener_id: u32, url: String, private: bool },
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
    SettingsChanged,
    Exit,
}

#[derive(Clone)]
struct DownloadEntry {
    id: u64,
    url: String,
    file_name: String,
    mime_type: String,
    status: &'static str,
    bytes_downloaded: i64,
    bytes_total: i64,
    error: String,
    path: String,
    created_at: u64,
    last_emit: Instant,
}

impl DownloadEntry {
    fn to_json(&self) -> serde_json::Value {
        json!({
            "id": self.id,
            "system_download_id": self.id,
            "url": self.url,
            "file_name": self.file_name,
            "mime_type": self.mime_type,
            "status": self.status,
            "bytes_downloaded": self.bytes_downloaded.max(0),
            "bytes_total": self.bytes_total.max(0),
            "error": if self.error.is_empty() { serde_json::Value::Null } else { json!(self.error) },
            "created_at": self.created_at,
            "path": self.path,
        })
    }
}

struct SmokeState {
    data_dir: std::path::PathBuf,
    ui_ready: bool,
    tab_loaded: bool,
    completed: bool,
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
    suggest_cache: Arc<SuggestCache>,
    ipc_secret: String,
    last_layout: Cell<(u32, u32, u32, u32)>,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Vec<Tab>,
    retired_tabs: Vec<Tab>,
    preclosed_tab: Option<u32>,
    closed_tabs: Vec<String>,
    active: usize,
    next_id: u32,
    blocker: Arc<AdBlocker>,
    adblock_enabled: Arc<AtomicBool>,
    unsaved_blocks: u64,
    storage: Arc<Mutex<Storage>>,
    downloads: Arc<Mutex<Vec<DownloadEntry>>>,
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

#[derive(Deserialize)]
struct DomScanMsg {
    id: u32,
    url: String,
    #[serde(default)]
    c: Vec<String>,
    #[serde(default)]
    i: Vec<String>,
}

fn build_protocol_response(
    req: wry::http::Request<Vec<u8>>,
    storage: &Arc<Mutex<Storage>>,
    suggest_cache: &Arc<SuggestCache>,
    downloads: &Arc<Mutex<Vec<DownloadEntry>>>,
    proxy: &EventLoopProxy<UserEvent>,
) -> wry::http::Response<Cow<'static, [u8]>> {
    let path = req.uri().path();
    let method = req.method().as_str();

    let resp = |mime: &str, body: Cow<'static, [u8]>| {
        wry::http::Response::builder()
            .header("Content-Type", mime)
            .header("Access-Control-Allow-Origin", "*")
            .body(body)
            .unwrap()
    };
    let json_resp = |val: serde_json::Value| resp("application/json", Cow::Owned(val.to_string().into_bytes()));

    match (method, path) {
        (_, "/assets/app.js") => resp(
            "application/javascript; charset=utf-8",
            Cow::Borrowed(include_bytes!("../../frontend/dist/assets/app.js")),
        ),
        (_, "/assets/app.css") => resp(
            "text/css; charset=utf-8",
            Cow::Borrowed(include_bytes!("../../frontend/dist/assets/app.css")),
        ),
        (_, "/logo.png") => resp("image/png", Cow::Borrowed(include_bytes!("../../ui/logo.png"))),
        (_, "/wallpapers/dunes.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/dunes.jpg"))),
        (_, "/wallpapers/alps.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/alps.jpg"))),
        (_, "/wallpapers/ocean.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/ocean.jpg"))),
        (_, "/wallpapers/city.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/city.jpg"))),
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
            let list: Vec<_> = downloads
                .lock()
                .map(|g| g.iter().rev().map(|d| d.to_json()).collect())
                .unwrap_or_default();
            json_resp(serde_json::to_value(list).unwrap_or_default())
        }
        ("POST", "/api/downloads/clear") => {
            if let Ok(mut g) = downloads.lock() {
                g.retain(|d| d.status == "running" || d.status == "pending");
            }
            json_resp(json!({"ok": true}))
        }
        ("POST", "/api/downloads/open-folder") => {
            if let Some(home) = std::env::var_os("USERPROFILE") {
                let dl = std::path::PathBuf::from(home).join("Downloads");
                let _ = std::process::Command::new("explorer.exe").arg(dl).spawn();
            }
            json_resp(json!({"ok": true}))
        }
        _ => resp(
            "text/html; charset=utf-8",
            Cow::Borrowed(include_bytes!("../../frontend/dist/index.html")),
        ),
    }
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
    let initial_settings = raw_storage.load_settings();
    let initial_session = raw_storage.load_session();
    let storage = Arc::new(Mutex::new(raw_storage));

    let blocker = AdBlocker::new_with_background_sync(&data);
    let adblock_enabled = Arc::new(AtomicBool::new(initial_settings.adblock_enabled));
    let suggest_cache = SuggestCache::new();
    let downloads: Arc<Mutex<Vec<DownloadEntry>>> = Arc::new(Mutex::new(Vec::new()));

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let ipc_secret = format!("nv_{nanos:x}_{}", std::process::id());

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

    let p_chrome = proxy.clone();
    let st_chrome = Arc::clone(&storage);
    let sc_chrome = Arc::clone(&suggest_cache);
    let dl_chrome = Arc::clone(&downloads);
    let pr_chrome = proxy.clone();
    let chrome = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_protocol_response(req, &st_chrome, &sc_chrome, &dl_chrome, &pr_chrome)
        })
        .with_url(&ui_surface_url("chrome"))
        .with_bounds(rect(0.0, 0.0, logical_size(&window).0, TAB_ROW_H + NAV_BAR_H))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_chrome.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let p_vtabs = proxy.clone();
    let st_vtabs = Arc::clone(&storage);
    let sc_vtabs = Arc::clone(&suggest_cache);
    let dl_vtabs = Arc::clone(&downloads);
    let pr_vtabs = proxy.clone();
    let vtabs = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_protocol_response(req, &st_vtabs, &sc_vtabs, &dl_vtabs, &pr_vtabs)
        })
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
    let dl_menu = Arc::clone(&downloads);
    let pr_menu = proxy.clone();
    let menu_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_protocol_response(req, &st_menu, &sc_menu, &dl_menu, &pr_menu)
        })
        .with_url(&ui_surface_url("menu"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_menu.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&menu_win)?;

    let p_omni = proxy.clone();
    let st_omni = Arc::clone(&storage);
    let sc_omni = Arc::clone(&suggest_cache);
    let dl_omni = Arc::clone(&downloads);
    let pr_omni = proxy.clone();
    let omni_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_custom_protocol("brows".into(), move |_id, req| {
            build_protocol_response(req, &st_omni, &sc_omni, &dl_omni, &pr_omni)
        })
        .with_url(&ui_surface_url("omnibox"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_omni.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&omni_win)?;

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
        suggest_cache,
        ipc_secret,
        last_layout: Cell::new((0, 0, 0, 0)),
        proxy,
        tabs: Vec::new(),
        retired_tabs: Vec::new(),
        preclosed_tab: None,
        closed_tabs: Vec::new(),
        active: 0,
        next_id: 1,
        blocker,
        adblock_enabled,
        unsaved_blocks: 0,
        storage,
        downloads,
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

    event_loop.run(move |event, _, cf| {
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
                    b.layout();
                    b.sync_ui();
                }
                WindowEvent::Moved(_) => {
                    b.hide_menu();
                    b.hide_omnibox();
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
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == menu_id => {
                if b.menu_opened_at.elapsed() >= Duration::from_millis(280) {
                    b.hide_menu();
                }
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
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.load_url(&target_url);
            let _ = t.webview.focus();
        }
    }

    fn new_tab(&mut self, url: &str, private: bool) -> wry::Result<()> {
        self.hide_omnibox();
        let id = self.next_id;
        self.next_id += 1;
        let (p1, p2, p3, p_proto, p_ipc, p_popup) = (
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
        );
        let st_proto = Arc::clone(&self.storage);
        let sc_proto = Arc::clone(&self.suggest_cache);
        let dl_proto = Arc::clone(&self.downloads);
        let st_nav = Arc::clone(&self.storage);
        let secret_prefix = format!("{}:", self.ipc_secret);
        let init_js =
            shield_script::build_tab_init_script(id, &self.ipc_secret, self.settings.adblock_enabled);
        let is_internal_target = omnibox::is_internal(url);

        // Build hidden while another tab (or retired tab) is visible on screen so WebView2 warms up
        // off-screen and cross-swaps cleanly without any unpainted frame blink.
        let show_immediately = self.tabs.is_empty() && self.retired_tabs.is_empty();

        let mut builder = WebViewBuilder::new()
            .with_background_color(DARK_BG)
            .with_visible(show_immediately)
            .with_custom_protocol("brows".into(), move |_id, req| {
                build_protocol_response(req, &st_proto, &sc_proto, &dl_proto, &p_proto)
            })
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
            .with_new_window_req_handler(move |popup_url, _features| {
                if !popup_url.is_empty() && popup_url != "about:blank" {
                    let _ = p_popup.send_event(UserEvent::OpenPopupTab {
                        opener_id: id,
                        url: popup_url,
                        private,
                    });
                }
                NewWindowResponse::Deny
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
                if omnibox::is_internal(&raw_url) {
                    return true;
                }
                let (do_strip, do_https) = st_nav
                    .lock()
                    .map(|g| {
                        let s = g.load_settings();
                        (s.strip_tracking, s.https_upgrade)
                    })
                    .unwrap_or((true, true));
                let mut clean = raw_url.clone();
                if do_strip {
                    clean = privacy::sanitize(&clean);
                }
                if do_https {
                    clean = privacy::upgrade_https(&clean);
                }
                if clean != raw_url {
                    if let Ok(g) = st_nav.lock() {
                        let mut s = g.load_settings();
                        s.trackers_blocked += 1;
                        let _ = g.save_settings(&s);
                    }
                    let _ = p3.send_event(UserEvent::Navigate(id, clean));
                    return false;
                }
                true
            });

        if is_internal_target {
            builder = builder.with_url(url);
        }

        let webview = builder.build_as_child(&self.window)?;

        // Attach WebView2 network & iframe adblock hooks BEFORE navigating external URLs
        engine::attach_chromium_hooks(
            id,
            &webview,
            Arc::clone(&self.blocker),
            Arc::clone(&self.adblock_enabled),
            self.proxy.clone(),
        );

        if !is_internal_target {
            let _ = webview.load_url(url);
        }

        self.tabs.push(Tab {
            id,
            webview,
            title: String::new(),
            url: url.into(),
            private,
            loading: true,
            revealed: show_immediately,
            can_go_back: false,
            can_go_forward: false,
            zoom: 100,
        });
        self.active = self.tabs.len() - 1;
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
            .downloads
            .lock()
            .map(|g| g.iter().rev().map(|d| d.to_json()).collect())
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
            UserEvent::OpenPopupTab { opener_id, url, private } => {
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
                let _ = self.new_tab(&url, private);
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
                if let Ok(mut g) = self.downloads.lock() {
                    if !g.iter().any(|d| d.id == id) {
                        g.push(DownloadEntry {
                            id,
                            url,
                            file_name,
                            mime_type,
                            status: "running",
                            bytes_downloaded: 0,
                            bytes_total,
                            error: String::new(),
                            path,
                            created_at: SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs(),
                            last_emit: Instant::now(),
                        });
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
                let mut should_sync = false;
                if let Ok(mut g) = self.downloads.lock() {
                    if let Some(d) = g.iter_mut().find(|d| d.id == id) {
                        let status_changed = d.status != status;
                        let mut total = if bytes_total > 0 { bytes_total } else { d.bytes_total };
                        let mut bytes = bytes_received.max(0);
                        if status == "completed" {
                            if total == 0 && !path.is_empty() {
                                total = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                            }
                            if bytes == 0 {
                                bytes = total;
                            }
                        }
                        let changed = status_changed
                            || d.bytes_downloaded != bytes
                            || d.bytes_total != total
                            || d.status == "running"
                            || d.error != error;
                        d.bytes_downloaded = bytes;
                        d.bytes_total = total;
                        d.status = status;
                        if !path.is_empty() {
                            d.path = path;
                        }
                        d.error = error;
                        if status_changed {
                            d.last_emit = Instant::now();
                            should_sync = true;
                        } else if changed && d.last_emit.elapsed() >= Duration::from_millis(120) {
                            d.last_emit = Instant::now();
                            should_sync = true;
                        }
                    }
                }
                if should_sync {
                    self.sync_ui();
                }
            }
            UserEvent::Exit => {}
        }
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
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(&url);
                    let _ = t.webview.focus();
                }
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
                if self.omni_open && !self.omni_items.is_empty() {
                    let idx = self.omni_selected.max(0) as usize;
                    if idx < self.omni_items.len()
                        && (idx > 0 || self.omni_items[0].command.is_some())
                    {
                        self.execute_omnibox_choice(idx);
                        return;
                    }
                }
                self.hide_omnibox();
                let url = omnibox::resolve_with_engine(&fallback, &self.settings.search_engine);
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(&url);
                    let _ = t.webview.focus();
                }
            }
            UiCommand::Home => {
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(HOME);
                }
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
                self.exit_all_fullscreen();
                self.open_or_focus_internal(DOWNLOADS_URL);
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
