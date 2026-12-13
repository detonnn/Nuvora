//! Deteksi URL vs kata kunci pencarian (default: Google).
use url::Url;

pub const NEWTAB_URL: &str = "http://brows.newtab/";
pub const HOME: &str = NEWTAB_URL;
const SEARCH: &str = "https://www.google.com/search?q=";

pub fn is_newtab(url: &str) -> bool {
    url == NEWTAB_URL || url.starts_with("http://brows.newtab") || url.starts_with("brows://newtab")
}

pub fn resolve_input(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return HOME.to_string();
    }
    if s.eq_ignore_ascii_case("brows://newtab") {
        return NEWTAB_URL.to_string();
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
    format!("{SEARCH}{q}")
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
    }

    #[test]
    fn detects_search() {
        assert_eq!(resolve_input("rust browser"), "https://www.google.com/search?q=rust+browser");
        assert_eq!(resolve_input("hello"), "https://www.google.com/search?q=hello");
        assert_eq!(resolve_input("  "), HOME);
    }
}
