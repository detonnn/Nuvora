use wry::WebView;

pub struct Tab {
    pub id: u32,
    pub webview: WebView,
    pub title: String,
    pub url: String,
    pub private: bool,
    pub loading: bool,
    pub zoom: u32,
}
