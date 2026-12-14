//! Nuvora Shields Engine — built on `adblock-rust` (Brave's native adblock engine).
//! Supports:
//! - Network request, iframe (`subdocument`), `$xhr`/`fetch`, and popup blocking
//! - Domain-specific, procedural CSS, and generic DOM class/ID cosmetic filtering
//! - Instant startup with embedded core rules + background auto-sync & disk caching of
//!   EasyList, EasyPrivacy, uBlock Origin Filters/Quick-Fixes, Peter Lowe, and ABPindo.

pub mod shield_script;

use ::adblock::cosmetic_filter_cache::ProceduralOrActionFilter;
use ::adblock::lists::{FilterSet, ParseOptions};
use ::adblock::request::Request;
use ::adblock::Engine;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

const BUILTIN_FILTERS: &str = include_str!("default_filters.txt");
const CACHE_FILENAME: &str = "remote_filters.txt";
const CACHE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

const REMOTE_FILTER_LISTS: &[&str] = &[
    // EasyList (global ad network & cosmetic rules)
    "https://easylist.to/easylist/easylist.txt",
    // EasyPrivacy (trackers, telemetry & analytics)
    "https://easylist.to/easylist/easyprivacy.txt",
    // Peter Lowe's Ad & Tracking Server List
    "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
    // uBlock Origin Ads & Quick-Fixes (YouTube & modern anti-adblock rules)
    "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt",
    "https://ublockorigin.github.io/uAssetsCDN/filters/quick-fixes.min.txt",
    // ABPindo (Indonesian news portals, blogs & regional ad networks)
    "https://raw.githubusercontent.com/ABPindo/indonesianadblockrules/master/subscriptions/abpindo.txt",
];

pub struct AdBlocker {
    engine: RwLock<Engine>,
}

impl AdBlocker {
    fn compile_engine(texts: &[&str]) -> Engine {
        let mut fs = FilterSet::new(false);
        let opts = ParseOptions::default();
        for text in texts {
            if !text.trim().is_empty() {
                fs.add_filter_list((*text).to_string(), opts);
            }
        }
        Engine::new_with_filter_set(fs)
    }

    /// Bangun engine dari baris-baris filter (format ABP/uBO).
    #[allow(dead_code)]
    pub fn from_rules(rules: &[String]) -> Self {
        Self::from_list_text(&rules.join("\n"))
    }

    /// Bangun dari teks filter list mentah (mis. isi easylist.txt).
    pub fn from_list_text(text: &str) -> Self {
        Self {
            engine: RwLock::new(Self::compile_engine(&[text])),
        }
    }

    /// Engine bawaan Nuvora dengan aturan pemblokir jaringan iklan, YouTube & pelacak utama.
    pub fn default_engine() -> Self {
        Self::from_list_text(BUILTIN_FILTERS)
    }

    /// Start immediately with built-in rules, then load cached EasyList/EasyPrivacy/uBO/ABPindo
    /// rules from `data_dir` and refresh stale lists in the background.
    pub fn new_with_background_sync(data_dir: &Path) -> Arc<Self> {
        let blocker = Arc::new(Self::default_engine());
        let cache_path = data_dir.join(CACHE_FILENAME);
        let target = Arc::clone(&blocker);

        std::thread::spawn(move || {
            let mut needs_refresh = true;

            // 1. Immediately hot-load existing disk cache if available
            if let Ok(cached) = std::fs::read_to_string(&cache_path) {
                if cached.len() > 1024 {
                    let upgraded = Self::compile_engine(&[BUILTIN_FILTERS, &cached]);
                    if let Ok(mut guard) = target.engine.write() {
                        *guard = upgraded;
                    }
                    if let Ok(meta) = std::fs::metadata(&cache_path) {
                        if let Ok(modified) = meta.modified() {
                            if SystemTime::now()
                                .duration_since(modified)
                                .map(|age| age < CACHE_MAX_AGE)
                                .unwrap_or(false)
                            {
                                needs_refresh = false;
                            }
                        }
                    }
                }
            }

            // 2. Download fresh filter lists if cache is missing or older than 24h
            if needs_refresh {
                if let Some(downloaded) = fetch_remote_filter_lists(&cache_path) {
                    let upgraded = Self::compile_engine(&[BUILTIN_FILTERS, &downloaded]);
                    if let Ok(mut guard) = target.engine.write() {
                        *guard = upgraded;
                    }
                }
            }
        });

        blocker
    }

    /// `req_type`: "script", "image", "stylesheet", "xmlhttprequest", "subdocument", "ping", dll.
    #[allow(dead_code)]
    pub fn should_block(&self, url: &str, source_url: &str, req_type: &str) -> bool {
        self.should_block_with_method(url, source_url, req_type, "")
    }

    /// Check network request with explicit HTTP method ("GET", "POST", etc.).
    pub fn should_block_with_method(
        &self,
        url: &str,
        source_url: &str,
        req_type: &str,
        method: &str,
    ) -> bool {
        let Ok(req) = Request::new(url, source_url, req_type, method) else {
            return false;
        };
        self.engine
            .read()
            .map(|eng| eng.check_network_request(&req).should_block())
            .unwrap_or(false)
    }

    /// Decide whether a `window.open` / target="_blank" popup URL from `opener_url` is an ad popup.
    pub fn should_block_popup(&self, popup_url: &str, opener_url: &str) -> bool {
        let src = if opener_url.is_empty() { popup_url } else { opener_url };
        self.should_block_with_method(popup_url, src, "subdocument", "GET")
            || self.should_block_with_method(popup_url, src, "other", "GET")
            || self.should_block_with_method(popup_url, src, "script", "GET")
    }

    /// Selector CSS spesifik-domain untuk cosmetic filtering.
    #[allow(dead_code)]
    pub fn hidden_selectors(&self, page_url: &str) -> Vec<String> {
        self.engine
            .read()
            .map(|eng| eng.url_cosmetic_resources(page_url).hide_selectors.into_iter().collect())
            .unwrap_or_default()
    }

    /// CSS siap-inject untuk menyembunyikan elemen iklan (domain-specific + procedural pure-CSS).
    pub fn cosmetic_css(&self, page_url: &str) -> String {
        self.cosmetic_css_for_dom(page_url, &[], &[])
    }

    /// Full cosmetic CSS combining domain-specific selectors, pure-CSS procedural rules,
    /// and generic EasyList/uBO/ABPindo class & ID rules matched against the page's live DOM.
    pub fn cosmetic_css_for_dom(
        &self,
        page_url: &str,
        classes: &[String],
        ids: &[String],
    ) -> String {
        let Ok(eng) = self.engine.read() else {
            return String::new();
        };

        let url_res = eng.url_cosmetic_resources(page_url);
        let mut hide_sels: Vec<String> = url_res.hide_selectors.into_iter().collect();
        let mut custom_rules = Vec::new();

        for raw_proc in &url_res.procedural_actions {
            if let Ok(parsed) = serde_json::from_str::<ProceduralOrActionFilter>(raw_proc) {
                if let Some((sel, style)) = parsed.as_css() {
                    if style.trim() == "display: none !important" {
                        hide_sels.push(sel);
                    } else {
                        custom_rules.push(format!("{sel}{{{style}}}"));
                    }
                }
            }
        }

        if !url_res.generichide && (!classes.is_empty() || !ids.is_empty()) {
            let generic_sels = eng.hidden_class_id_selectors(classes, ids, &url_res.exceptions);
            hide_sels.extend(generic_sels);
        }

        let mut out = String::new();
        if !hide_sels.is_empty() {
            // Chunk large selector lists into groups of 512 so Chromium's CSS parser stays fast & safe
            for chunk in hide_sels.chunks(512) {
                out.push_str(&chunk.join(","));
                out.push_str("{display:none!important}\n");
            }
        }
        for rule in custom_rules {
            out.push_str(&rule);
            out.push('\n');
        }
        out
    }
}

fn fetch_remote_filter_lists(cache_path: &PathBuf) -> Option<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;

    rt.block_on(async {
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NuvoraShields/1.0")
            .timeout(Duration::from_secs(20))
            .build()
            .ok()?;

        let mut combined = String::with_capacity(4 * 1024 * 1024);
        for &list_url in REMOTE_FILTER_LISTS {
            if let Ok(resp) = client.get(list_url).send().await {
                if resp.status().is_success() {
                    if let Ok(body) = resp.text().await {
                        if body.len() > 256 {
                            combined.push_str("\n! --- Source: ");
                            combined.push_str(list_url);
                            combined.push_str(" ---\n");
                            combined.push_str(&body);
                            combined.push('\n');
                        }
                    }
                }
            }
        }

        if combined.len() > 1024 {
            let tmp_path = cache_path.with_extension("tmp");
            if std::fs::write(&tmp_path, &combined).is_ok() {
                let _ = std::fs::rename(&tmp_path, cache_path);
            }
            Some(combined)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> AdBlocker {
        AdBlocker::from_list_text(
            "||ads.example.com^\n\
             @@||ads.example.com/allowed.js\n\
             ||ads.example.com/forced.js$important\n\
             ||tracker.net^$third-party\n\
             ||xhr-ad.example.net/bid$xmlhttprequest\n\
             news.com##.ad-banner\n\
             ##.generic-ad-box\n\
             ###top_ad_slot",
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
    fn exception_rule_wins_unless_important() {
        let e = engine();
        assert!(!e.should_block("https://ads.example.com/allowed.js", "https://news.com/", "script"));
        assert!(e.should_block("https://ads.example.com/forced.js", "https://news.com/", "script"));
    }

    #[test]
    fn third_party_and_xhr_options() {
        let e = engine();
        assert!(e.should_block("https://tracker.net/t.gif", "https://news.com/", "image"));
        assert!(!e.should_block("https://tracker.net/t.gif", "https://tracker.net/", "image"));
        assert!(e.should_block_with_method(
            "https://xhr-ad.example.net/bid",
            "https://news.com/",
            "xmlhttprequest",
            "POST"
        ));
    }

    #[test]
    fn cosmetic_domain_and_generic_dom_selectors() {
        let e = engine();
        assert!(e.hidden_selectors("https://news.com/").contains(&".ad-banner".to_string()));
        let dom_css = e.cosmetic_css_for_dom(
            "https://portalberita.id/artikel",
            &["generic-ad-box".into(), "clean-article".into()],
            &["top_ad_slot".into(), "main-content".into()],
        );
        assert!(dom_css.contains(".generic-ad-box"));
        assert!(dom_css.contains("#top_ad_slot"));
        assert!(!dom_css.contains("clean-article"));
    }

    #[test]
    fn default_engine_blocks_youtube_and_common_ad_networks() {
        let e = AdBlocker::default_engine();
        assert!(e.should_block(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/",
            "script"
        ));
        assert!(e.should_block(
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://www.youtube.com/watch?v=abc",
            "xmlhttprequest"
        ));
        assert!(e.should_block(
            "https://www.youtube.com/api/stats/ads?ver=2",
            "https://www.youtube.com/watch?v=abc",
            "xmlhttprequest"
        ));
        assert!(e.should_block(
            "https://www.youtube.com/youtubei/v1/player/ad_break?prettyPrint=false",
            "https://www.youtube.com/watch?v=abc",
            "xmlhttprequest"
        ));
        assert!(e.should_block_popup(
            "https://serve.popads.net/c?id=123",
            "https://streaming-site.example/"
        ));
        assert!(e.should_block(
            "https://jsc.mgid.com/s/i/site.123.js",
            "https://berita.co.id/",
            "script"
        ));
        // Must NOT block actual YouTube video stream or UI assets!
        assert!(!e.should_block(
            "https://rr3---sn-npoe7nez.googlevideo.com/videoplayback?expire=123",
            "https://www.youtube.com/watch?v=abc",
            "media"
        ));
        assert!(!e.should_block(
            "https://i.ytimg.com/vi/abc/hqdefault.jpg",
            "https://www.youtube.com/",
            "image"
        ));
        let yt_css = e.cosmetic_css("https://www.youtube.com/");
        assert!(yt_css.contains("ytd-ad-slot-renderer"));
        assert!(yt_css.contains("#player-ads"));
    }
}
