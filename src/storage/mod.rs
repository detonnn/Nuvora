//! SQLite: settings, history, bookmarks, session tabs, dan pengaturan Shields per-situs.
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history(
    id INTEGER PRIMARY KEY,
    url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    visited_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS bookmarks(
    id INTEGER PRIMARY KEY,
    url TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS site_settings(
    host TEXT PRIMARY KEY,
    shields INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS kv_store(
    key TEXT PRIMARY KEY,
    val TEXT NOT NULL
);
";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // Get started & New Tab Page
    pub profile_name: String,
    pub startup_mode: String,   // "newtab" | "continue" | "custom"
    pub startup_urls: String,   // newline/comma separated URLs
    pub newtab_shows: String,   // "dashboard" | "blank"

    // Appearance
    pub theme: String,          // "dark" | "midnight" | "light"
    pub bookmarks_bar: String,  // "newtab" | "always" | "never"
    pub show_tab_search: bool,
    pub show_home_button: bool,
    pub autocomplete: bool,
    pub ac_history: bool,
    pub ac_bookmarks: bool,
    pub ac_quick_cmds: bool,
    pub search_engine: String,  // "google" | "duckduckgo" | "brave" | "bing"

    // Tabs
    pub vertical_tabs: bool,
    pub hide_tab_close: bool,
    pub middle_click_close: bool,
    pub scrollable_tabs: bool,
    pub tab_hover_mode: String, // "card" | "tooltip" | "none"
    pub inactive_tabs_dim: bool,

    // Privacy & Shields
    pub adblock_enabled: bool,
    pub https_upgrade: bool,
    pub strip_tracking: bool,
    pub clear_on_exit: bool,
    pub trackers_blocked: u64,
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            profile_name: "Person 1".into(),
            startup_mode: "newtab".into(),
            startup_urls: "https://www.google.com".into(),
            newtab_shows: "dashboard".into(),
            theme: "dark".into(),
            bookmarks_bar: "newtab".into(),
            show_tab_search: true,
            show_home_button: false,
            autocomplete: true,
            ac_history: true,
            ac_bookmarks: true,
            ac_quick_cmds: true,
            search_engine: "google".into(),
            vertical_tabs: false,
            hide_tab_close: false,
            middle_click_close: true,
            scrollable_tabs: false,
            tab_hover_mode: "card".into(),
            inactive_tabs_dim: true,
            adblock_enabled: true,
            https_upgrade: true,
            strip_tracking: true,
            clear_on_exit: false,
            trackers_blocked: 0,
            onboarding_completed: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookmarkItem {
    pub id: i64,
    pub url: String,
    pub title: String,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn load_settings(&self) -> AppSettings {
        self.conn
            .query_row("SELECT val FROM kv_store WHERE key='settings'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &AppSettings) -> rusqlite::Result<()> {
        let json = serde_json::to_string(s).unwrap_or_default();
        self.conn.execute(
            "INSERT INTO kv_store(key,val) VALUES('settings',?1) ON CONFLICT(key) DO UPDATE SET val=excluded.val",
            params![json],
        )?;
        Ok(())
    }

    pub fn save_session(&self, urls: &[String]) {
        if let Ok(json) = serde_json::to_string(urls) {
            let _ = self.conn.execute(
                "INSERT INTO kv_store(key,val) VALUES('session',?1) ON CONFLICT(key) DO UPDATE SET val=excluded.val",
                params![json],
            );
        }
    }

    pub fn load_session(&self) -> Vec<String> {
        self.conn
            .query_row("SELECT val FROM kv_store WHERE key='session'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn add_history(&self, url: &str, title: &str) -> rusqlite::Result<()> {
        self.conn
            .execute(
                "INSERT INTO history(url,title,visited_at) VALUES(?1,?2,strftime('%s','now'))",
                params![url, title],
            )
            .map(|_| ())
    }

    pub fn list_history(&self, limit: usize) -> Vec<HistoryItem> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id,url,title,visited_at FROM history ORDER BY id DESC LIMIT ?1")
        else {
            return Vec::new();
        };
        stmt.query_map(params![limit as i64], |r| {
            Ok(HistoryItem {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                visited_at: r.get(3)?,
            })
        })
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn delete_history(&self, id: i64) {
        let _ = self.conn.execute("DELETE FROM history WHERE id=?1", params![id]);
    }

    pub fn clear_history(&self) {
        let _ = self.conn.execute("DELETE FROM history", []);
    }

    pub fn list_bookmarks(&self) -> Vec<BookmarkItem> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id,url,title FROM bookmarks ORDER BY id ASC")
        else {
            return Vec::new();
        };
        stmt.query_map([], |r| {
            Ok(BookmarkItem {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            })
        })
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.conn
            .query_row("SELECT 1 FROM bookmarks WHERE url=?1", params![url], |_| Ok(()))
            .is_ok()
    }

    pub fn toggle_bookmark(&self, url: &str, title: &str) -> bool {
        if self.is_bookmarked(url) {
            let _ = self.conn.execute("DELETE FROM bookmarks WHERE url=?1", params![url]);
            false
        } else {
            let clean_title = if title.trim().is_empty() { url } else { title };
            let _ = self.conn.execute(
                "INSERT OR IGNORE INTO bookmarks(url,title,created_at) VALUES(?1,?2,strftime('%s','now'))",
                params![url, clean_title],
            );
            true
        }
    }

    pub fn delete_bookmark(&self, id: i64) {
        let _ = self.conn.execute("DELETE FROM bookmarks WHERE id=?1", params![id]);
    }

    pub fn update_bookmark(&self, id: i64, title: &str, url: &str) -> bool {
        let clean_url = url.trim();
        if clean_url.is_empty() {
            return false;
        }
        let clean_title = if title.trim().is_empty() { clean_url } else { title.trim() };
        self.conn
            .execute(
                "UPDATE bookmarks SET title=?1, url=?2 WHERE id=?3",
                params![clean_title, clean_url, id],
            )
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn insert_bookmark_if_new(&self, url: &str, title: &str) -> bool {
        let clean_url = url.trim();
        if clean_url.is_empty() || self.is_bookmarked(clean_url) {
            return false;
        }
        let clean_title = if title.trim().is_empty() { clean_url } else { title.trim() };
        self.conn
            .execute(
                "INSERT OR IGNORE INTO bookmarks(url,title,created_at) VALUES(?1,?2,strftime('%s','now'))",
                params![clean_url, clean_title],
            )
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn search_bookmarks(&self, query: &str, limit: usize) -> Vec<BookmarkItem> {
        let q = query.trim().to_ascii_lowercase();
        let all = self.list_bookmarks();
        if q.is_empty() {
            return all.into_iter().take(limit).collect();
        }
        all.into_iter()
            .filter(|b| {
                b.title.to_ascii_lowercase().contains(&q)
                    || b.url.to_ascii_lowercase().contains(&q)
            })
            .take(limit)
            .collect()
    }

    pub fn search_history_distinct(&self, query: &str, limit: usize) -> Vec<HistoryItem> {
        let q = query.trim().to_ascii_lowercase();
        let recent = self.list_history(250);
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for item in recent {
            if !seen.insert(item.url.clone()) {
                continue;
            }
            if q.is_empty()
                || item.title.to_ascii_lowercase().contains(&q)
                || item.url.to_ascii_lowercase().contains(&q)
            {
                out.push(item);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_settings_bookmarks_history_and_session_across_reopen() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "nuvora_storage_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("nuvora.db");

        {
            let store = Storage::open(&db_path).unwrap();
            let mut cfg = store.load_settings();
            cfg.profile_name = "Explorer".to_string();
            cfg.search_engine = "duckduckgo".to_string();
            cfg.trackers_blocked = 42;
            store.save_settings(&cfg).unwrap();

            assert!(store.toggle_bookmark("https://rust-lang.org/", "Rust"));
            let bms = store.list_bookmarks();
            assert_eq!(bms.len(), 1);
            assert!(store.update_bookmark(bms[0].id, "Rust Official", "https://www.rust-lang.org/"));
            store.add_history("https://rust-lang.org/learn", "Learn Rust").unwrap();
            store.save_session(&["https://rust-lang.org/".to_string()]);
        }

        {
            let reopened = Storage::open(&db_path).unwrap();
            let cfg = reopened.load_settings();
            assert_eq!(cfg.profile_name, "Explorer");
            assert_eq!(cfg.search_engine, "duckduckgo");
            assert_eq!(cfg.trackers_blocked, 42);
            assert!(reopened.is_bookmarked("https://www.rust-lang.org/"));
            assert_eq!(reopened.list_bookmarks()[0].title, "Rust Official");
            assert_eq!(reopened.list_bookmarks().len(), 1);
            assert_eq!(reopened.list_history(10).len(), 1);
            assert_eq!(reopened.load_session(), vec!["https://rust-lang.org/".to_string()]);
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
