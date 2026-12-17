//! Omnibox suggestion engine:
//! - Instant Quick Commands (English & Indonesian keywords)
//! - Matching Bookmarks & Distinct Browsing History from SQLite
//! - Curated Popular Website quick-completions
//! - Non-blocking live search keyword suggestions (Google / DuckDuckGo autocomplete)
use crate::browser::omnibox;
use crate::storage::{AppSettings, Storage};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone, Serialize)]
pub struct SuggestionItem {
    pub kind: &'static str, // "search" | "site" | "command" | "bookmark" | "history"
    pub title: String,
    pub subtitle: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

pub struct SuggestCache {
    live_keywords: Mutex<HashMap<String, Vec<String>>>,
    inflight: Mutex<HashSet<String>>,
}

impl SuggestCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            live_keywords: Mutex::new(HashMap::new()),
            inflight: Mutex::new(HashSet::new()),
        })
    }

    pub fn get_cached(&self, key: &str) -> Option<Vec<String>> {
        self.live_keywords
            .lock()
            .ok()
            .and_then(|g| g.get(key).cloned())
    }

    pub fn spawn_live_fetch<F>(
        self: &Arc<Self>,
        raw_query: &str,
        engine: &str,
        on_ready: F,
    ) where
        F: FnOnce(String) + Send + 'static,
    {
        let q = raw_query.trim().to_string();
        let key = q.to_ascii_lowercase();
        if key.chars().count() < 2 || key.contains("://") {
            return;
        }
        if self.get_cached(&key).is_some() {
            return;
        }
        if let Ok(mut inf) = self.inflight.lock() {
            if !inf.insert(key.clone()) {
                return;
            }
        }

        let cache = Arc::clone(self);
        let eng = engine.to_string();
        std::thread::spawn(move || {
            let fetched = fetch_remote_keywords(&q, &eng).unwrap_or_default();
            if let Ok(mut map) = cache.live_keywords.lock() {
                if map.len() > 256 {
                    map.clear();
                }
                map.insert(key.clone(), fetched);
            }
            if let Ok(mut inf) = cache.inflight.lock() {
                inf.remove(&key);
            }
            on_ready(q);
        });
    }
}

fn fetch_remote_keywords(query: &str, engine: &str) -> Option<Vec<String>> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;

    rt.block_on(async {
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Nuvora/1.0")
            .timeout(Duration::from_millis(1400))
            .build()
            .ok()?;

        // DuckDuckGo /ac/ returns `[{"phrase":"..."}, ...]` while Google / Firefox client returns `["q", ["s1","s2",...]]`
        if engine == "duckduckgo" || engine == "brave" {
            let url = format!("https://duckduckgo.com/ac/?q={encoded}&type=list");
            if let Ok(resp) = client.get(&url).send().await {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = val.get(1).and_then(|v| v.as_array()) {
                        let list: Vec<String> = arr
                            .iter()
                            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .take(6)
                            .collect();
                        if !list.is_empty() {
                            return Some(list);
                        }
                    }
                }
            }
        }

        let g_url = format!(
            "https://suggestqueries.google.com/complete/search?client=firefox&q={encoded}"
        );
        let resp = client.get(&g_url).send().await.ok()?;
        let val = resp.json::<serde_json::Value>().await.ok()?;
        let arr = val.get(1)?.as_array()?;
        let out: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .take(6)
            .collect();
        Some(out)
    })
}

const QUICK_COMMANDS: &[(&[&str], &str, &str, &str)] = &[
    (
        &["settings", "pengaturan", "setelan", "theme", "tema", "shield", "adblock", "import", "default"],
        "Open Nuvora Settings",
        "Quick command • Customize appearance, Shields & default browser",
        "open:settings",
    ),
    (
        &["history", "riwayat", "recent"],
        "Open Browsing History",
        "Quick command • Ctrl+H",
        "open:history",
    ),
    (
        &["bookmarks", "bookmark", "favorit", "saved"],
        "Open Bookmarks Manager",
        "Quick command • Ctrl+B",
        "open:bookmarks",
    ),
    (
        &["private", "incognito", "inprivate", "samaran"],
        "New Private Tab",
        "Quick command • Ctrl+Shift+N",
        "newp",
    ),
    (
        &["fullscreen", "full screen", "layar penuh", "f11"],
        "Toggle Fullscreen Mode",
        "Quick command • F11",
        "fullscreen",
    ),
    (
        &["downloads", "download", "unduhan"],
        "Open Downloads Manager",
        "Quick command • Ctrl+J",
        "downloads",
    ),
    (
        &["clear", "delete history", "hapus riwayat", "bersihkan"],
        "Clear Browsing History",
        "Quick command • Ctrl+Shift+Del",
        "clear:data",
    ),
    (
        &["devtools", "inspect", "console", "developer"],
        "Open Developer Tools",
        "Quick command • F12",
        "devtools",
    ),
];

const POPULAR_SITES: &[(&str, &str, &[&str])] = &[
    ("YouTube", "https://www.youtube.com/", &["youtube", "yt", "video"]),
    ("Google", "https://www.google.com/", &["google"]),
    ("GitHub", "https://github.com/", &["github", "git"]),
    ("WhatsApp Web", "https://web.whatsapp.com/", &["whatsapp", "wa"]),
    ("Gmail", "https://mail.google.com/", &["gmail", "email", "mail"]),
    ("ChatGPT", "https://chatgpt.com/", &["chatgpt", "openai", "gpt"]),
    ("Gemini", "https://gemini.google.com/", &["gemini"]),
    ("Claude", "https://claude.ai/", &["claude"]),
    ("Reddit", "https://www.reddit.com/", &["reddit"]),
    ("Wikipedia", "https://www.wikipedia.org/", &["wikipedia", "wiki"]),
    ("X (Twitter)", "https://x.com/", &["twitter", "x.com"]),
    ("Instagram", "https://www.instagram.com/", &["instagram", "ig"]),
    ("Tokopedia", "https://www.tokopedia.com/", &["tokopedia", "tokped"]),
    ("Shopee", "https://shopee.co.id/", &["shopee"]),
    ("Spotify", "https://open.spotify.com/", &["spotify", "music"]),
    ("Netflix", "https://www.netflix.com/", &["netflix"]),
];

fn engine_display_name(engine: &str) -> &'static str {
    match engine {
        "duckduckgo" => "DuckDuckGo",
        "brave" => "Brave Search",
        "bing" => "Bing",
        _ => "Google",
    }
}

fn looks_like_url(q: &str) -> bool {
    let s = q.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return false;
    }
    let low = s.to_ascii_lowercase();
    if low.starts_with("http://")
        || low.starts_with("https://")
        || low.starts_with("nuvora://")
        || low.starts_with("brows://")
        || low.starts_with("localhost")
    {
        return true;
    }
    s.contains('.') && !s.ends_with('.')
}

/// Awal kata cocok dengan host (tanpa www), judul, atau URL penuh.
fn prefix_match(q_low: &str, url: &str, title: &str) -> bool {
    if q_low.chars().count() < 2 {
        return false;
    }
    let host = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    host.starts_with(q_low)
        || title.to_ascii_lowercase().starts_with(q_low)
        || url.to_ascii_lowercase().starts_with(q_low)
}

/// URL history/bookmark yang prefix-nya cocok, dipilih dari jumlah kunjungan (tie: terbaru).
fn top_url_candidate(q_low: &str, settings: &AppSettings, storage: &Storage) -> Option<SuggestionItem> {
    if q_low.chars().count() < 2 {
        return None;
    }
    let mut counts: HashMap<String, (i64, i64, SuggestionItem)> = HashMap::new();

    if settings.ac_history {
        for h in storage.list_history(400) {
            if omnibox::is_search_result_url(&h.url) || !prefix_match(q_low, &h.url, &h.title) {
                continue;
            }
            let title = if h.title.is_empty() { h.url.clone() } else { h.title };
            let entry = counts.entry(h.url.clone()).or_insert_with(|| {
                (
                    0,
                    0,
                    SuggestionItem {
                        kind: "history",
                        title,
                        subtitle: h.url.clone(),
                        value: h.url.clone(),
                        command: None,
                    },
                )
            });
            entry.0 += 1;
            entry.1 = entry.1.max(h.visited_at);
        }
    }

    if settings.ac_bookmarks {
        for b in storage.search_bookmarks(q_low, 20) {
            if omnibox::is_search_result_url(&b.url) || !prefix_match(q_low, &b.url, &b.title) {
                continue;
            }
            let title = if b.title.is_empty() { b.url.clone() } else { b.title };
            counts
                .entry(b.url.clone())
                .or_insert((
                    0,
                    0,
                    SuggestionItem {
                        kind: "bookmark",
                        title,
                        subtitle: format!("Bookmark • {}", b.url),
                        value: b.url.clone(),
                        command: None,
                    },
                ))
                .0 += 5;
        }
    }

    counts
        .into_values()
        .max_by_key(|(visits, recency, _)| (*visits, *recency))
        .map(|(_, _, item)| item)
}

pub fn build_suggestions(
    raw_query: &str,
    settings: &AppSettings,
    storage: &Storage,
    cache: &SuggestCache,
) -> Vec<SuggestionItem> {
    if !settings.autocomplete {
        return Vec::new();
    }

    let q = raw_query.trim();
    let q_low = q.to_ascii_lowercase();
    let eng_label = engine_display_name(&settings.search_engine);
    let mut out: Vec<SuggestionItem> = Vec::with_capacity(8);
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut seen_queries: HashSet<String> = HashSet::new();

    // Empty focus state: surface top bookmarks/recent sites + quick actions immediately
    if q.is_empty() {
        if settings.ac_bookmarks {
            for b in storage.search_bookmarks("", 3) {
                if seen_urls.insert(b.url.clone()) {
                    out.push(SuggestionItem {
                        kind: "bookmark",
                        title: if b.title.is_empty() { b.url.clone() } else { b.title },
                        subtitle: format!("Bookmark • {}", b.url),
                        value: b.url,
                        command: None,
                    });
                }
            }
        }
        if settings.ac_history && out.len() < 4 {
            for h in storage.search_history_distinct("", 8) {
                if out.len() >= 4 {
                    break;
                }
                if !omnibox::is_search_result_url(&h.url) && seen_urls.insert(h.url.clone()) {
                    out.push(SuggestionItem {
                        kind: "history",
                        title: if h.title.is_empty() { h.url.clone() } else { h.title },
                        subtitle: h.url.clone(),
                        value: h.url,
                        command: None,
                    });
                }
            }
        }
        if settings.ac_quick_cmds {
            for &(_, title, subtitle, cmd) in QUICK_COMMANDS.iter().take(3) {
                if out.len() >= 7 {
                    break;
                }
                out.push(SuggestionItem {
                    kind: "command",
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    value: title.to_string(),
                    command: Some(cmd.to_string()),
                });
            }
        }
        return out;
    }

    // 1. Explicit URL navigates as-is, then frequent prefix match, then search.
    if looks_like_url(q) {
        let resolved = omnibox::resolve_with_engine(q, &settings.search_engine);
        seen_urls.insert(resolved.clone());
        out.push(SuggestionItem {
            kind: "site",
            title: q.to_string(),
            subtitle: format!("Open {}", resolved),
            value: resolved,
            command: None,
        });
    } else if let Some(item) = top_url_candidate(&q_low, settings, storage) {
        seen_urls.insert(item.value.clone());
        out.push(item);
    } else {
        seen_queries.insert(q_low.clone());
        out.push(SuggestionItem {
            kind: "search",
            title: q.to_string(),
            subtitle: format!("Search with {eng_label}"),
            value: q.to_string(),
            command: None,
        });
    }

    // 2. Quick Commands (if enabled)
    if settings.ac_quick_cmds && q_low.len() >= 2 {
        for &(triggers, title, subtitle, cmd) in QUICK_COMMANDS {
            if triggers.iter().any(|t| t.starts_with(&q_low) || q_low.starts_with(t))
                || title.to_ascii_lowercase().contains(&q_low)
            {
                out.push(SuggestionItem {
                    kind: "command",
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    value: title.to_string(),
                    command: Some(cmd.to_string()),
                });
                if out.len() >= 3 {
                    break;
                }
            }
        }
    }

    // 3. Matching Bookmarks
    if settings.ac_bookmarks {
        for b in storage.search_bookmarks(&q_low, 2) {
            if seen_urls.insert(b.url.clone()) {
                out.push(SuggestionItem {
                    kind: "bookmark",
                    title: if b.title.is_empty() { b.url.clone() } else { b.title },
                    subtitle: format!("Bookmark • {}", b.url),
                    value: b.url,
                    command: None,
                });
            }
        }
    }

    // 4. Matching Popular Quick Sites
    if settings.ac_quick_cmds && q_low.len() >= 2 {
        for &(name, url, aliases) in POPULAR_SITES {
            if out.len() >= 6 {
                break;
            }
            let matched = name.to_ascii_lowercase().starts_with(&q_low)
                || aliases.iter().any(|a| a.starts_with(&q_low));
            if matched && seen_urls.insert(url.to_string()) {
                out.push(SuggestionItem {
                    kind: "site",
                    title: name.to_string(),
                    subtitle: url.to_string(),
                    value: url.to_string(),
                    command: None,
                });
            }
        }
    }

    // 5. Matching Browsing History
    if settings.ac_history && out.len() < 7 {
        for h in storage.search_history_distinct(&q_low, 6) {
            if out.len() >= 7 {
                break;
            }
            if !omnibox::is_search_result_url(&h.url) && seen_urls.insert(h.url.clone()) {
                out.push(SuggestionItem {
                    kind: "history",
                    title: if h.title.is_empty() { h.url.clone() } else { h.title },
                    subtitle: h.url.clone(),
                    value: h.url,
                    command: None,
                });
            }
        }
    }

    // 6. Live Search Engine Keyword Suggestions (from async SuggestCache)
    if let Some(keywords) = cache.get_cached(&q_low) {
        for kw in keywords {
            if out.len() >= 8 {
                break;
            }
            let kw_low = kw.to_ascii_lowercase();
            if seen_queries.insert(kw_low) {
                out.push(SuggestionItem {
                    kind: "search",
                    title: kw.clone(),
                    subtitle: format!("Search with {eng_label}"),
                    value: kw,
                    command: None,
                });
            }
        }
    }

    out.truncate(8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_search_quick_commands_and_bookmarks() {
        let store = Storage::in_memory().unwrap();
        store.insert_bookmark_if_new("https://metropolis.example/guide", "Metropolis Guide");
        let cache = SuggestCache::new();
        let cfg = AppSettings::default();

        let items = build_suggestions("metropolis", &cfg, &store, &cache);
        assert!(!items.is_empty());
        assert_eq!(items[0].kind, "bookmark");
        assert_eq!(items[0].title, "Metropolis Guide");

        let cmd_items = build_suggestions("pengaturan", &cfg, &store, &cache);
        assert!(cmd_items
            .iter()
            .any(|i| i.kind == "command" && i.command.as_deref() == Some("open:settings")));
    }

    #[test]
    fn frequent_prefix_history_suggestion_wins_index_zero() {
        let store = Storage::in_memory().unwrap();
        for _ in 0..3 {
            store
                .add_history("https://github.com/detonnn/Nuvora", "Nuvora GitHub")
                .unwrap();
        }
        store.add_history("https://gitlab.com/other", "Other").unwrap();
        let cache = SuggestCache::new();
        let cfg = AppSettings::default();

        let items = build_suggestions("git", &cfg, &store, &cache);
        assert_eq!(items[0].kind, "history");
        assert_eq!(items[0].value, "https://github.com/detonnn/Nuvora");
        assert_eq!(items.iter().filter(|i| i.value == items[0].value).count(), 1);
    }

    #[test]
    fn search_result_history_is_not_suggested_as_url() {
        let store = Storage::in_memory().unwrap();
        store
            .add_history(
                "https://www.google.com/search?q=rust+browser",
                "rust browser - Google Search",
            )
            .unwrap();
        let cache = SuggestCache::new();
        let cfg = AppSettings::default();

        let items = build_suggestions("rust", &cfg, &store, &cache);
        assert!(items.iter().all(|i| !omnibox::is_search_result_url(&i.value)));
        assert_eq!(items[0].kind, "search");
        assert_eq!(items[0].title, "rust");
    }
}
