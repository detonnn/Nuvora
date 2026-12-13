//! Wrapper tipis di atas adblock-rust (EasyList/EasyPrivacy compatible).
use ::adblock::lists::{FilterSet, ParseOptions};
use ::adblock::request::Request;
use ::adblock::Engine;

pub struct AdBlocker {
    engine: Engine,
}

impl AdBlocker {
    /// Bangun engine dari baris-baris filter (format ABP/uBO).
    #[allow(dead_code)]
    pub fn from_rules(rules: &[String]) -> Self {
        Self::from_list_text(&rules.join("\n"))
    }

    /// Bangun dari teks filter list mentah (mis. isi easylist.txt).
    pub fn from_list_text(text: &str) -> Self {
        let mut fs = FilterSet::new(false);
        fs.add_filter_list(text.to_string(), ParseOptions::default());
        Self { engine: Engine::new_with_filter_set(fs) }
    }

    /// Engine bawaan Nuvora dengan aturan pemblokir jaringan iklan & pelacak utama.
    pub fn default_engine() -> Self {
        Self::from_list_text(include_str!("default_filters.txt"))
    }

    /// `req_type`: "script", "image", "stylesheet", "xmlhttprequest", "document", dll.
    pub fn should_block(&self, url: &str, source_url: &str, req_type: &str) -> bool {
        Request::new(url, source_url, req_type, "")
            .map(|r| {
                let res = self.engine.check_network_request(&r);
                res.filter.is_some() && res.exception.is_none()
            })
            .unwrap_or(false)
    }

    /// Selector CSS spesifik-domain untuk cosmetic filtering.
    pub fn hidden_selectors(&self, page_url: &str) -> Vec<String> {
        self.engine.url_cosmetic_resources(page_url).hide_selectors.into_iter().collect()
    }

    /// CSS siap-inject untuk menyembunyikan elemen iklan.
    pub fn cosmetic_css(&self, page_url: &str) -> String {
        let sels = self.hidden_selectors(page_url);
        if sels.is_empty() {
            String::new()
        } else {
            format!("{}{{display:none!important}}", sels.join(","))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> AdBlocker {
        AdBlocker::from_list_text(
            "||ads.example.com^\n\
             @@||ads.example.com/allowed.js\n\
             ||tracker.net^$third-party\n\
             news.com##.ad-banner",
        )
    }

    #[test]
    fn blocks_ad_domain() {
        assert!(engine().should_block("https://ads.example.com/banner.js", "https://news.com/", "script"));
    }

    #[test]
    fn allows_clean_request() {
        assert!(!engine().should_block("https://cdn.news.com/app.js", "https://news.com/", "script"));
    }

    #[test]
    fn exception_rule_wins() {
        assert!(!engine().should_block("https://ads.example.com/allowed.js", "https://news.com/", "script"));
    }

    #[test]
    fn third_party_option() {
        let e = engine();
        assert!(e.should_block("https://tracker.net/t.gif", "https://news.com/", "image"));
        assert!(!e.should_block("https://tracker.net/t.gif", "https://tracker.net/", "image"));
    }

    #[test]
    fn cosmetic_selectors() {
        let e = engine();
        assert!(e.hidden_selectors("https://news.com/").contains(&".ad-banner".to_string()));
        assert!(e.cosmetic_css("https://other.org/").is_empty());
    }

    #[test]
    fn default_engine_blocks_common_trackers() {
        let e = AdBlocker::default_engine();
        assert!(e.should_block("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", "https://example.com/", "script"));
        assert!(e.should_block("https://www.google-analytics.com/analytics.js", "https://example.com/", "script"));
        assert!(!e.should_block("https://github.com/assets/app.js", "https://github.com/", "script"));
    }
}
