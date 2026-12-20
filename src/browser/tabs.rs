use wry::WebView;

pub struct Tab {
    pub id: u32,
    pub webview: WebView,
    pub title: String,
    pub url: String,
    pub private: bool,
    pub trusted: bool,
    pub loading: bool,
    pub revealed: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom: u32,
}
