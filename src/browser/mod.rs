//! Browser shell: window utama, popup menu native, vertical/horizontal tabs, dan custom protocol.
mod omnibox;
mod tabs;

use crate::{
    privacy,
    storage::{AppSettings, Storage},
};
use omnibox::{BOOKMARKS_URL, HISTORY_URL, HOME, SETTINGS_URL};
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tabs::Tab;
use tao::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::WindowBuilderExtWindows,
    window::{Fullscreen, Icon, ResizeDirection, Window, WindowBuilder},
};
use wry::{dpi, PageLoadEvent, Rect, WebView, WebViewBuilder};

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
    Navigate(u32, String),
    SettingsChanged,
    Exit,
}

struct Browser {
    window: Window,
    chrome: WebView,
    vtabs: WebView,
    menu_win: Window,
    menu_wv: WebView,
    menu_open: bool,
    menu_opened_at: Instant,
    ipc_secret: String,
    last_layout: Cell<(u32, u32, u32, u32)>,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Vec<Tab>,
    closed_tabs: Vec<String>,
    active: usize,
    next_id: u32,
    storage: Arc<Mutex<Storage>>,
    settings: AppSettings,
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

fn make_tab_init_script(secret: &str) -> String {
    format!(
        r#"(()=>{{
const TOK="{secret}:";
const raw=window.ipc&&window.ipc.postMessage?window.ipc.postMessage.bind(window.ipc):null;
if(!raw)return;
try{{delete window.ipc;}}catch(_){{}}
const send=m=>raw(TOK+m);
window.addEventListener('mousedown',()=>send('menu:close'),true);
window.addEventListener('mouseup',e=>{{
  if(e.button===3){{e.preventDefault();send('back');}}
  else if(e.button===4){{e.preventDefault();send('fwd');}}
}},true);
let wAcc=0,wTs=0;
window.addEventListener('wheel',e=>{{
  if(!e.ctrlKey)return;
  e.preventDefault();
  e.stopPropagation();
  const now=performance.now();
  if(now-wTs>250)wAcc=0;
  wTs=now;
  wAcc+=e.deltaY;
  if(Math.abs(wAcc)>=35){{
    send(wAcc<0?'zoom:in':'zoom:out');
    wAcc=0;
  }}
}},{{passive:false,capture:true}});
window.addEventListener('keydown',e=>{{
  const k=(e.key||'').toLowerCase();
  const c=e.code||'';
  if(e.key==='F5'){{e.preventDefault();send('reload');return;}}
  if(e.key==='F6'){{e.preventDefault();send('focus_url');return;}}
  if(e.key==='F11'){{e.preventDefault();send('fullscreen');return;}}
  if(e.altKey&&!e.ctrlKey&&!e.metaKey){{
    if(k==='d'){{e.preventDefault();send('focus_url');}}
    else if(e.key==='ArrowLeft'){{e.preventDefault();send('back');}}
    else if(e.key==='ArrowRight'){{e.preventDefault();send('fwd');}}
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
}})();"#
    )
}

fn build_protocol_response(
    req: wry::http::Request<Vec<u8>>,
    storage: &Arc<Mutex<Storage>>,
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
        (_, "/logo.png") => resp("image/png", Cow::Borrowed(include_bytes!("../../ui/logo.png"))),
        (_, "/wallpapers/dunes.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/dunes.jpg"))),
        (_, "/wallpapers/alps.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/alps.jpg"))),
        (_, "/wallpapers/ocean.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/ocean.jpg"))),
        (_, "/wallpapers/city.jpg") => resp("image/jpeg", Cow::Borrowed(include_bytes!("../../ui/wallpapers/city.jpg"))),
        (_, "/chrome") => resp("text/html; charset=utf-8", Cow::Borrowed(include_bytes!("../../ui/chrome.html"))),
        (_, "/settings") | (_, "/history") | (_, "/bookmarks") => {
            resp("text/html; charset=utf-8", Cow::Borrowed(include_bytes!("../../ui/settings.html")))
        }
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
        _ => resp("text/html; charset=utf-8", Cow::Borrowed(include_bytes!("../../ui/newtab.html"))),
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join("Nuvora");
    std::fs::create_dir_all(&data)?;
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));

    let raw_storage = Storage::open(&data.join("nuvora.db")).or_else(|_| Storage::in_memory())?;
    let initial_settings = raw_storage.load_settings();
    let initial_session = raw_storage.load_session();
    let storage = Arc::new(Mutex::new(raw_storage));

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

    let p_chrome = proxy.clone();
    let chrome = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_html(include_str!("../../ui/chrome.html"))
        .with_bounds(rect(0.0, 0.0, logical_size(&window).0, TAB_ROW_H + NAV_BAR_H))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_chrome.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let p_vtabs = proxy.clone();
    let st_vtabs = Arc::clone(&storage);
    let pr_vtabs = proxy.clone();
    let vtabs = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_custom_protocol("brows".into(), move |_id, req| build_protocol_response(req, &st_vtabs, &pr_vtabs))
        .with_url("http://brows.internal/chrome?vtabs=1")
        .with_bounds(rect(0.0, NAV_BAR_H, VTABS_W, 700.0))
        .with_visible(initial_settings.vertical_tabs)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_vtabs.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let p_menu = proxy.clone();
    let menu_wv = WebViewBuilder::new()
        .with_background_color(DARK_BG)
        .with_html(include_str!("../../ui/menu.html"))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p_menu.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&menu_win)?;

    let mut b = Browser {
        window,
        chrome,
        vtabs,
        menu_win,
        menu_wv,
        menu_open: false,
        menu_opened_at: Instant::now(),
        ipc_secret,
        last_layout: Cell::new((0, 0, 0, 0)),
        proxy,
        tabs: Vec::new(),
        closed_tabs: Vec::new(),
        active: 0,
        next_id: 1,
        storage,
        settings: initial_settings,
    };

    let startup_urls: Vec<String> = match b.settings.startup_mode.as_str() {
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
                    b.layout();
                    b.sync_ui();
                }
                WindowEvent::Moved(_) => b.hide_menu(),
                _ => {}
            },
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == menu_id => {
                // Abaikan focus jitter Win32 tepat saat menu baru dibuka
                if b.menu_opened_at.elapsed() >= Duration::from_millis(280) {
                    b.hide_menu();
                }
            }
            Event::UserEvent(UserEvent::Exit) => {
                b.hide_menu();
                b.on_exit();
                *cf = ControlFlow::Exit;
            }
            Event::UserEvent(e) => b.handle(e),
            _ => {}
        }
    });
}

impl Browser {
    fn on_exit(&self) {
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

    fn top_height(&self) -> f64 {
        let tabs_h = if self.settings.vertical_tabs { 0.0 } else { TAB_ROW_H };
        let bm_h = if self.show_bookmarks_bar() { BM_BAR_H } else { 0.0 };
        tabs_h + NAV_BAR_H + bm_h
    }

    fn side_width(&self) -> f64 {
        if self.settings.vertical_tabs { VTABS_W } else { 0.0 }
    }

    fn content_rect(&self) -> Rect {
        let (w, h) = logical_size(&self.window);
        let top = self.top_height();
        let side = self.side_width();
        rect(side, top, w - side, h - top)
    }

    fn layout(&self) {
        let (w, h) = logical_size(&self.window);
        let top = self.top_height();
        let side = self.side_width();
        let key = (w as u32, h as u32, top as u32, side as u32);
        if self.last_layout.get() == key {
            return;
        }
        self.last_layout.set(key);

        let _ = self.chrome.set_bounds(rect(0.0, 0.0, w, top));
        let _ = self.vtabs.set_visible(self.settings.vertical_tabs);
        if self.settings.vertical_tabs {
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
        let lx = (pos.x as f64 / scale) + win_w - mw - 8.0;
        let ly = (pos.y as f64 / scale) + self.top_height() + 4.0;
        self.menu_win.set_inner_size(LogicalSize::new(mw, MENU_H));
        self.menu_win.set_outer_position(LogicalPosition::new(lx.max(0.0), ly.max(0.0)));
    }

    fn open_menu(&mut self) {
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

    fn new_tab(&mut self, url: &str, private: bool) -> wry::Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        let (p1, p2, p3, p_proto, p_ipc) = (
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
        );
        let st_proto = Arc::clone(&self.storage);
        let st_nav = Arc::clone(&self.storage);
        let secret_prefix = format!("{}:", self.ipc_secret);
        let init_js = make_tab_init_script(&self.ipc_secret);

        let webview = WebViewBuilder::new()
            .with_background_color(DARK_BG)
            .with_custom_protocol("brows".into(), move |_id, req| build_protocol_response(req, &st_proto, &p_proto))
            .with_initialization_script(&init_js)
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                if let Some(cmd) = req.body().strip_prefix(&secret_prefix) {
                    let _ = p_ipc.send_event(UserEvent::Ipc(cmd.to_string()));
                }
            })
            .with_url(url)
            .with_bounds(self.content_rect())
            .with_incognito(private)
            .with_devtools(cfg!(debug_assertions))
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
            })
            .build_as_child(&self.window)?;

        self.tabs.push(Tab {
            id,
            webview,
            title: String::new(),
            url: url.into(),
            private,
            loading: true,
            zoom: 100,
        });
        self.active = self.tabs.len() - 1;
        self.show_active();
        if omnibox::is_newtab(url) {
            self.focus_omnibox();
        }
        Ok(())
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Pindahkan fokus ke tab tetangga terlebih dahulu sebelum animasi tutup selesai (anti-blink).
    fn preclose_tab(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if i == self.active && self.tabs.len() > 1 {
            let next = if i > 0 { i - 1 } else { 1 };
            self.active = next;
            if let Some(nt) = self.tabs.get(self.active) {
                let _ = nt.webview.set_visible(true);
            }
            let _ = self.tabs[i].webview.set_visible(false);
            self.layout();
        }
    }

    fn close_tab(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if !self.tabs[i].private && !omnibox::is_newtab(&self.tabs[i].url) {
            self.closed_tabs.push(self.tabs[i].url.clone());
        }
        if self.tabs.len() == 1 {
            // Buat tab baru dulu agar layar tidak pernah kosong/blink putih, baru hapus tab lama
            let _ = self.new_tab(HOME, false);
            let old = self.tabs.remove(0);
            self.active = 0;
            self.show_active();
            let _ = old.webview.set_visible(false);
            drop(old);
            self.focus_omnibox();
            return;
        }
        let next_active = if i < self.active {
            self.active - 1
        } else if i == self.active && self.active >= self.tabs.len() - 1 {
            self.tabs.len() - 2
        } else {
            self.active
        };
        // Tampilkan tab pengganti DULU sebelum melepas WebView lama -> bebas kedip (zero blink)!
        let replacement_idx = if next_active >= i { next_active + 1 } else { next_active };
        if let Some(rep) = self.tabs.get(replacement_idx) {
            let _ = rep.webview.set_visible(true);
        }
        let removed = self.tabs.remove(i);
        let _ = removed.webview.set_visible(false);
        self.active = next_active;
        self.show_active();
        drop(removed);
    }

    fn switch_to(&mut self, id: u32) {
        if let Some(i) = self.index(id) {
            if i != self.active {
                self.active = i;
                self.show_active();
            }
        }
    }

    fn show_active(&self) {
        self.layout();
        // 1) Tampilkan tab aktif dulu supaya tidak ada frame kosong
        if let Some(active_tab) = self.tabs.get(self.active) {
            let _ = active_tab.webview.set_visible(true);
            if omnibox::is_newtab(&active_tab.url) {
                self.focus_omnibox();
            } else {
                let _ = active_tab.webview.focus();
            }
        }
        // 2) Baru sembunyikan tab lain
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
        let z = next_zoom.clamp(30, 300);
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
            .map(|t| json!({"id": t.id, "title": t.title, "url": t.url, "private": t.private, "loading": t.loading}))
            .collect();
        let a = self.tabs.get(self.active);
        let cur_url = a.map_or("", |t| t.url.as_str());
        let (bookmarked, bookmarks) = self
            .storage
            .lock()
            .map(|g| (g.is_bookmarked(cur_url), g.list_bookmarks()))
            .unwrap_or((false, Vec::new()));

        let state = json!({
            "tabs": tabs,
            "active": a.map(|t| t.id),
            "url": cur_url,
            "private": a.map_or(false, |t| t.private),
            "loading": a.map_or(false, |t| t.loading),
            "zoom": a.map_or(100, |t| t.zoom),
            "bookmarked": bookmarked,
            "bookmarks": bookmarks,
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
            UserEvent::Ipc(m) => self.ipc(&m),
            UserEvent::SettingsChanged => {
                if let Ok(g) = self.storage.lock() {
                    self.settings = g.load_settings();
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
                let Some(i) = self.index(id) else { return };
                let prev_new = omnibox::is_newtab(&self.tabs[i].url);
                let now_new = omnibox::is_newtab(&url);
                let t = &mut self.tabs[i];
                t.loading = started;
                t.url = url;
                if !started && !t.private && t.url.starts_with("http") && !omnibox::is_internal(&t.url) {
                    if let Ok(g) = self.storage.lock() {
                        let _ = g.add_history(&t.url, &t.title);
                    }
                }
                if i == self.active && prev_new != now_new {
                    self.layout();
                }
                self.sync_ui();
            }
            UserEvent::Navigate(id, url) => {
                if let Some(i) = self.index(id) {
                    let _ = self.tabs[i].webview.load_url(&url);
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

    fn ipc(&mut self, msg: &str) {
        let (cmd, arg) = msg.split_once(':').unwrap_or((msg, ""));
        let id: u32 = arg.parse().unwrap_or(0);
        match cmd {
            "ready" => self.sync_ui(),
            "win" => match arg {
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
            "focus_url" => self.focus_omnibox(),
            "key_close" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let tid = t.id;
                    if self.settings.vertical_tabs || self.tabs.len() <= 1 {
                        self.close_tab(tid);
                    } else {
                        let _ = self.chrome.evaluate_script(&format!("window.animateClose&&window.animateClose({tid})"));
                    }
                }
            }
            "tab" => {
                if self.tabs.is_empty() {
                    return;
                }
                if arg == "next" {
                    self.active = (self.active + 1) % self.tabs.len();
                    self.show_active();
                } else if arg == "prev" {
                    self.active = if self.active == 0 { self.tabs.len() - 1 } else { self.active - 1 };
                    self.show_active();
                } else if let Some(n) = arg.strip_prefix("idx:").and_then(|s| s.parse::<usize>().ok()) {
                    let target = if n == 9 { self.tabs.len() - 1 } else { (n - 1).min(self.tabs.len() - 1) };
                    self.active = target;
                    self.show_active();
                }
            }
            "menu" => match arg {
                "toggle" => self.open_menu(),
                "close" => self.hide_menu(),
                "expand:1" => self.position_menu(true),
                "expand:0" => self.position_menu(false),
                _ => {}
            },
            "nav" | "home" => {
                let url = if cmd == "home" {
                    HOME.to_string()
                } else {
                    omnibox::resolve_with_engine(arg, &self.settings.search_engine)
                };
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(&url);
                }
            }
            "open" => match arg {
                "settings" => self.open_or_focus_internal(SETTINGS_URL),
                "history" => self.open_or_focus_internal(HISTORY_URL),
                "bookmarks" => self.open_or_focus_internal(BOOKMARKS_URL),
                _ => {}
            },
            "bookmark" => {
                if arg == "toggle" {
                    if let Some(t) = self.tabs.get(self.active) {
                        if !omnibox::is_internal(&t.url) {
                            if let Ok(g) = self.storage.lock() {
                                g.toggle_bookmark(&t.url, &t.title);
                            }
                        }
                    }
                } else if let Some(del_id) = arg.strip_prefix("del:").and_then(|s| s.parse::<i64>().ok()) {
                    if let Ok(g) = self.storage.lock() {
                        g.delete_bookmark(del_id);
                    }
                }
                self.layout();
                self.sync_ui();
            }
            "zoom" => {
                const STEPS: &[u32] = &[25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
                let cur = self.tabs.get(self.active).map_or(100, |t| t.zoom);
                match arg {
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
            "reopen" => {
                if let Some(last_url) = self.closed_tabs.pop() {
                    let _ = self.new_tab(&last_url, false);
                }
            }
            "bmbar" if arg == "toggle" => {
                self.settings.bookmarks_bar = if self.show_bookmarks_bar() { "never".into() } else { "always".into() };
                if let Ok(g) = self.storage.lock() {
                    let _ = g.save_settings(&self.settings);
                }
                self.last_layout.set((0, 0, 0, 0));
                self.layout();
                self.sync_ui();
            }
            "fullscreen" => {
                let next = if self.window.fullscreen().is_some() {
                    None
                } else {
                    Some(Fullscreen::Borderless(None))
                };
                self.window.set_fullscreen(next);
            }
            "newwin" => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            "downloads" => {
                if let Some(home) = std::env::var_os("USERPROFILE") {
                    let dl = std::path::PathBuf::from(home).join("Downloads");
                    let _ = std::process::Command::new("explorer.exe").arg(dl).spawn();
                }
            }
            "clear" if arg == "data" => {
                if let Ok(g) = self.storage.lock() {
                    g.clear_history();
                }
                self.open_or_focus_internal(HISTORY_URL);
            }
            "print" => self.eval_active("window.print()"),
            "back" => self.eval_active("history.back()"),
            "fwd" => self.eval_active("history.forward()"),
            "reload" => self.eval_active("location.reload()"),
            "stop" => {
                self.eval_active("window.stop()");
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.loading = false;
                }
                self.sync_ui();
            }
            "new" | "newp" => {
                let _ = self.new_tab(HOME, cmd == "newp");
            }
            "preclose" => self.preclose_tab(id),
            "close" => self.close_tab(id),
            "switch" => self.switch_to(id),
            _ => {}
        }
    }
}
