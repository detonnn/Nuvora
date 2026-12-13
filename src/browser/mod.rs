//! Browser shell: window, chrome UI (webview atas), dan tab (webview anak).
mod omnibox;
mod tabs;

use crate::{privacy, storage::Storage};
use omnibox::HOME;
use serde_json::json;
use tabs::Tab;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{dpi, PageLoadEvent, Rect, WebView, WebViewBuilder};

const CHROME_H: f64 = 80.0;

pub enum UserEvent {
    Ipc(String),
    Title(u32, String),
    Loading(u32, bool, String),
    Navigate(u32, String),
}

struct Browser {
    window: Window,
    chrome: WebView,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u32,
    storage: Storage,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: dpi::LogicalPosition::new(x, y).into(), size: dpi::LogicalSize::new(w, h).into() }
}

fn logical_size(w: &Window) -> (f64, f64) {
    let s = w.inner_size().to_logical::<f64>(w.scale_factor());
    (s.width, s.height)
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_default().join("Brows");
    std::fs::create_dir_all(&data)?;
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));
    let storage = Storage::open(&data.join("brows.db")).or_else(|_| Storage::in_memory())?;

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Brows")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)?;

    let p = proxy.clone();
    let chrome = WebViewBuilder::new()
        .with_html(include_str!("../../ui/chrome.html"))
        .with_bounds(rect(0.0, 0.0, logical_size(&window).0, CHROME_H))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = p.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build_as_child(&window)?;

    let mut b = Browser { window, chrome, proxy, tabs: Vec::new(), active: 0, next_id: 1, storage };
    b.new_tab(HOME, false)?;

    event_loop.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *cf = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => b.layout(),
            Event::UserEvent(e) => b.handle(e),
            _ => {}
        }
    });
}

impl Browser {
    fn content_rect(&self) -> Rect {
        let (w, h) = logical_size(&self.window);
        rect(0.0, CHROME_H, w, (h - CHROME_H).max(0.0))
    }

    fn new_tab(&mut self, url: &str, private: bool) -> wry::Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        let (p1, p2, p3) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let webview = WebViewBuilder::new()
            .with_custom_protocol("brows".into(), |_id, _req| {
                wry::http::Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::Borrowed(include_bytes!("../../ui/newtab.html") as &[u8]))
                    .unwrap()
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
            .with_navigation_handler(move |url| {
                // Buang parameter tracking sebelum request dikirim.
                let clean = privacy::sanitize(&url);
                if clean != url {
                    let _ = p3.send_event(UserEvent::Navigate(id, clean));
                    return false;
                }
                true
            })
            .build_as_child(&self.window)?;
        self.tabs.push(Tab { id, webview, title: String::new(), url: url.into(), private, loading: true });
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

    fn close_tab(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        drop(self.tabs.remove(i)); // menghancurkan WebView -> RAM dibebaskan
        if self.tabs.is_empty() {
            let _ = self.new_tab(HOME, false);
            return;
        }
        if i < self.active || self.active >= self.tabs.len() {
            self.active -= 1;
        }
        self.show_active();
    }

    fn switch_to(&mut self, id: u32) {
        if let Some(i) = self.index(id) {
            self.active = i;
            self.show_active();
        }
    }

    fn show_active(&self) {
        for (i, t) in self.tabs.iter().enumerate() {
            let _ = t.webview.set_visible(i == self.active);
        }
        self.sync_ui();
    }

    fn layout(&self) {
        let (w, _) = logical_size(&self.window);
        let _ = self.chrome.set_bounds(rect(0.0, 0.0, w, CHROME_H));
        let r = self.content_rect();
        for t in &self.tabs {
            let _ = t.webview.set_bounds(r);
        }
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

    fn sync_ui(&self) {
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|t| json!({"id": t.id, "title": t.title, "url": t.url, "private": t.private, "loading": t.loading}))
            .collect();
        let a = self.tabs.get(self.active);
        let state = json!({
            "tabs": tabs,
            "active": a.map(|t| t.id),
            "url": a.map_or("", |t| t.url.as_str()),
            "private": a.map_or(false, |t| t.private),
            "loading": a.map_or(false, |t| t.loading),
        });
        let _ = self.chrome.evaluate_script(&format!("window.render&&window.render({state})"));
    }

    fn handle(&mut self, e: UserEvent) {
        match e {
            UserEvent::Ipc(m) => self.ipc(&m),
            UserEvent::Title(id, title) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].title = title;
                    self.sync_ui();
                }
            }
            UserEvent::Loading(id, started, url) => {
                let Some(i) = self.index(id) else { return };
                let t = &mut self.tabs[i];
                t.loading = started;
                t.url = url;
                if !started && !t.private && t.url.starts_with("http") && !omnibox::is_newtab(&t.url) {
                    let _ = self.storage.add_history(&t.url, &t.title);
                }
                self.sync_ui();
            }
            UserEvent::Navigate(id, url) => {
                if let Some(i) = self.index(id) {
                    let _ = self.tabs[i].webview.load_url(&url);
                }
            }
        }
    }

    fn ipc(&mut self, msg: &str) {
        let (cmd, arg) = msg.split_once(':').unwrap_or((msg, ""));
        let id: u32 = arg.parse().unwrap_or(0);
        match cmd {
            "ready" => self.sync_ui(),
            "nav" | "home" => {
                let url = if cmd == "home" { HOME.to_string() } else { omnibox::resolve_input(arg) };
                if let Some(t) = self.tabs.get(self.active) {
                    let _ = t.webview.load_url(&url);
                }
            }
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
            "close" => self.close_tab(id),
            "switch" => self.switch_to(id),
            _ => {}
        }
    }
}
