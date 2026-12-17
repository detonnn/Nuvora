//! Deteksi URL vs kata kunci pencarian + internal pages (`brows://` / `nuvora://`).
use url::Url;

pub const INTERNAL_ORIGIN: &str = "http://brows.internal";
pub const NEWTAB_URL: &str = "http://brows.internal/newtab";
pub const SETTINGS_URL: &str = "http://brows.internal/settings";
pub const HISTORY_URL: &str = "http://brows.internal/history";
pub const BOOKMARKS_URL: &str = "http://brows.internal/bookmarks";
pub const DOWNLOADS_URL: &str = "http://brows.internal/downloads";
pub const HOME: &str = NEWTAB_URL;

pub fn is_newtab(url: &str) -> bool {
    url == NEWTAB_URL
        || url == "http://brows.internal/"
        || url.starts_with("http://brows.newtab")
        || url.starts_with("brows://newtab")
        || url.starts_with("nuvora://newtab")
}

pub fn is_internal(url: &str) -> bool {
    url.starts_with(INTERNAL_ORIGIN) || is_newtab(url)
}

pub fn search_prefix(engine: &str) -> &'static str {
    match engine {
        "duckduckgo" => "https://duckduckgo.com/?q=",
        "brave" => "https://search.brave.com/search?q=",
        "bing" => "https://www.bing.com/search?q=",
        _ => "https://www.google.com/search?q=",
    }
}

pub fn resolve_input(input: &str) -> String {
    resolve_with_engine(input, "google")
}

pub fn resolve_with_engine(input: &str, engine: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return HOME.to_string();
    }
    let low = s.to_ascii_lowercase();
    for prefix in ["brows://", "nuvora://", "chrome://"] {
        if let Some(rest) = low.strip_prefix(prefix) {
            let page = rest.trim_matches('/');
            return match page {
                "" | "newtab" => NEWTAB_URL.to_string(),
                "settings" => SETTINGS_URL.to_string(),
                "history" => HISTORY_URL.to_string(),
                "bookmarks" => BOOKMARKS_URL.to_string(),
                "downloads" => DOWNLOADS_URL.to_string(),
                _ => format!("{INTERNAL_ORIGIN}/{page}"),
            };
        }
    }
    if let Ok(u) = Url::parse(s) {
        if matches!(u.scheme(), "http" | "https" | "file" | "about" | "data") {
            return u.to_string();
        }
    }
    if !s.contains(char::is_whitespace) {
        let scheme = if s.starts_with("localhost") || s.starts_with("127.") { "http" } else { "https" };
        if let Ok(u) = Url::parse(&format!("{scheme}://{s}")) {
            if u.host_str().map_or(false, |h| h == "localhost" || (h.contains('.') && !h.ends_with('.'))) {
                return u.to_string();
            }
        }
    }
    let q: String = url::form_urlencoded::byte_serialize(s.as_bytes()).collect();
    format!("{}{q}", search_prefix(engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_urls() {
        assert_eq!(resolve_input("example.com"), "https://example.com/");
        assert_eq!(resolve_input("https://rust-lang.org/learn"), "https://rust-lang.org/learn");
        assert_eq!(resolve_input("localhost:3000"), "http://localhost:3000/");
        assert_eq!(resolve_input("about:blank"), "about:blank");
        assert_eq!(resolve_input("nuvora://settings"), SETTINGS_URL);
        assert_eq!(resolve_input("brows://history"), HISTORY_URL);
        assert_eq!(resolve_input("nuvora://downloads"), DOWNLOADS_URL);
    }

    #[test]
    fn detects_search() {
        assert_eq!(resolve_input("rust browser"), "https://www.google.com/search?q=rust+browser");
        assert_eq!(resolve_input("hello"), "https://www.google.com/search?q=hello");
        assert_eq!(resolve_with_engine("rust", "duckduckgo"), "https://duckduckgo.com/?q=rust");
        assert_eq!(resolve_input("  "), HOME);
    }
}
