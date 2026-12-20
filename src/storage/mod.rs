//! SQLite: settings, history, bookmarks, session tabs, downloads, dan pengaturan Shields per-situs.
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
CREATE TABLE IF NOT EXISTS downloads(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL,
    file_name TEXT NOT NULL,
    path TEXT NOT NULL DEFAULT '',
    mime_type TEXT NOT NULL DEFAULT '',
    bytes_downloaded INTEGER NOT NULL DEFAULT 0,
    bytes_total INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    error TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    completed_at INTEGER,
    checksum TEXT
);
CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads(created_at DESC, id DESC);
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
    pub download_dir: String,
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
            download_dir: String::new(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: i64,
    pub url: String,
    pub file_name: String,
    pub path: String,
    pub mime_type: String,
    pub bytes_downloaded: i64,
    pub bytes_total: i64,
    pub status: String,
    pub error: String,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub checksum: Option<String>,
}

fn row_to_download(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    Ok(DownloadRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        file_name: row.get(2)?,
        path: row.get(3)?,
        mime_type: row.get(4)?,
        bytes_downloaded: row.get(5)?,
        bytes_total: row.get(6)?,
        status: row.get(7)?,
        error: row.get(8)?,
        created_at: row.get(9)?,
        completed_at: row.get(10)?,
        checksum: row.get(11)?,
    })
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

    pub fn insert_download(
        &self,
        url: &str,
        file_name: &str,
        path: &str,
        mime_type: &str,
        bytes_total: i64,
        created_at: i64,
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO downloads(url,file_name,path,mime_type,bytes_downloaded,bytes_total,status,error,created_at)
             VALUES(?1,?2,?3,?4,0,?5,'running','',?6)",
            params![
                url,
                file_name,
                path,
                mime_type,
                bytes_total.max(0),
                created_at
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_download(
        &self,
        id: i64,
        bytes_downloaded: i64,
        bytes_total: i64,
        status: &str,
        path: &str,
        error: &str,
        completed_at: Option<i64>,
    ) -> rusqlite::Result<bool> {
        self.conn
            .execute(
                "UPDATE downloads SET
                    bytes_downloaded=?1,
                    bytes_total=?2,
                    status=?3,
                    path=CASE WHEN ?4 <> '' THEN ?4 ELSE path END,
                    error=?5,
                    completed_at=COALESCE(?6, completed_at)
                 WHERE id=?7",
                params![
                    bytes_downloaded.max(0),
                    bytes_total.max(0),
                    status,
                    path,
                    error,
                    completed_at,
                    id
                ],
            )
            .map(|n| n > 0)
    }

    pub fn get_download(&self, id: i64) -> Option<DownloadRecord> {
        self.conn
            .query_row(
                "SELECT id,url,file_name,path,mime_type,bytes_downloaded,bytes_total,status,error,created_at,completed_at,checksum
                 FROM downloads WHERE id=?1",
                params![id],
                row_to_download,
            )
            .ok()
    }

    pub fn list_downloads(&self) -> Vec<DownloadRecord> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,url,file_name,path,mime_type,bytes_downloaded,bytes_total,status,error,created_at,completed_at,checksum
             FROM downloads ORDER BY created_at DESC, id DESC",
        ) else {
            return Vec::new();
        };
        stmt.query_map([], row_to_download)
            .ok()
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn delete_download(&self, id: i64) -> bool {
        // Defense in depth: active downloads can never be silently removed from history.
        self.conn
            .execute(
                "DELETE FROM downloads WHERE id=?1 AND status NOT IN ('running','pending')",
                params![id],
            )
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn clear_finished_downloads(&self) -> usize {
        self.conn
            .execute(
                "DELETE FROM downloads WHERE status NOT IN ('running','pending')",
                [],
            )
            .unwrap_or(0)
    }

    pub fn mark_download_missing(&self, id: i64) {
        let _ = self.conn.execute(
            "UPDATE downloads SET status='missing', error='File no longer exists at its saved location.' WHERE id=?1",
            params![id],
        );
    }

    /// Startup recovery: never auto-restarts unfinished downloads, and flags missing completed files.
    pub fn recover_downloads(&self) {
        let _ = self.conn.execute(
            "UPDATE downloads
             SET status='interrupted',
                 error=CASE WHEN error='' THEN 'Download interrupted when Nuvora closed' ELSE error END
             WHERE status IN ('running','pending')",
            [],
        );
        self.reconcile_download_files();
    }

    /// Re-checks completed/missing rows against disk; updates only rows whose file state changed.
    pub fn reconcile_download_files(&self) {
        let mut rows = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,status,path FROM downloads WHERE status IN ('completed','missing')",
        ) {
            if let Ok(mapped) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }) {
                rows.extend(mapped.filter_map(Result::ok));
            }
        }
        for (id, status, path) in rows {
            let exists = !path.trim().is_empty() && Path::new(&path).is_file();
            if status == "completed" && !exists {
                self.mark_download_missing(id);
            } else if status == "missing" && exists {
                let _ = self.conn.execute(
                    "UPDATE downloads SET status='completed', error='' WHERE id=?1",
                    params![id],
                );
            }
        }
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

    fn temp_db(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "nuvora_storage_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("nuvora.db");
        (dir, db)
    }

    #[test]
    fn persists_download_lifecycle_and_recovers_on_reopen() {
        let (dir, db_path) = temp_db("downloads");
        let kept = dir.join("kept.pdf");
        let gone = dir.join("gone.zip");
        std::fs::write(&kept, b"pdf").unwrap();
        std::fs::write(&gone, b"zip").unwrap();

        let (running_id, pending_id, completed_id, missing_id);
        {
            let store = Storage::open(&db_path).unwrap();
            running_id = store
                .insert_download("https://example.com/a.bin", "a.bin", "C:\\Downloads\\a.bin", "application/octet-stream", 100, 1_700_000_000)
                .unwrap();
            pending_id = store
                .insert_download("https://example.com/b.bin", "b.bin", "C:\\Downloads\\b.bin", "", 0, 1_700_000_001)
                .unwrap();
            completed_id = store
                .insert_download("https://example.com/kept.pdf", "kept.pdf", kept.to_string_lossy().as_ref(), "application/pdf", 3, 1_700_000_002)
                .unwrap();
            missing_id = store
                .insert_download("https://example.com/gone.zip", "gone.zip", gone.to_string_lossy().as_ref(), "application/zip", 3, 1_700_000_003)
                .unwrap();
            assert!(store
                .update_download(
                    completed_id,
                    3,
                    3,
                    "completed",
                    kept.to_string_lossy().as_ref(),
                    "",
                    Some(1_700_000_010)
                )
                .unwrap());
            assert!(store
                .update_download(
                    missing_id,
                    3,
                    3,
                    "completed",
                    gone.to_string_lossy().as_ref(),
                    "",
                    Some(1_700_000_011)
                )
                .unwrap());
            assert_eq!(store.list_downloads().len(), 4);
        }
        std::fs::remove_file(&gone).unwrap();
        {
            let reopened = Storage::open(&db_path).unwrap();
            reopened.recover_downloads();
            let list = reopened.list_downloads();
            // Restored newest-first with no duplicates.
            assert_eq!(list.len(), 4);
            let running = reopened.get_download(running_id).unwrap();
            assert_eq!(running.status, "interrupted");
            assert!(running.error.contains("interrupted"));
            assert_eq!(reopened.get_download(pending_id).unwrap().status, "interrupted");
            let completed = reopened.get_download(completed_id).unwrap();
            assert_eq!(completed.status, "completed");
            assert_eq!(completed.completed_at, Some(1_700_000_010));
            assert_eq!(completed.bytes_downloaded, 3);
            let missing = reopened.get_download(missing_id).unwrap();
            assert_eq!(missing.status, "missing");
            assert!(missing.error.contains("no longer exists"));

            // A moved file is detected as missing; restoring it re-completes the row.
            let moved = dir.join("gone-moved.zip");
            std::fs::rename(dir.join("kept.pdf"), &moved).unwrap();
            reopened.reconcile_download_files();
            assert_eq!(reopened.get_download(completed_id).unwrap().status, "missing");
            std::fs::rename(&moved, dir.join("kept.pdf")).unwrap();
            reopened.reconcile_download_files();
            assert_eq!(reopened.get_download(completed_id).unwrap().status, "completed");

            // Removing history never touches the file on disk.
            assert!(reopened.delete_download(missing_id));
            assert!(kept.exists());
            // Clear finished history keeps active work and leaves files intact.
            let active_id = reopened
                .insert_download("https://example.com/c.bin", "c.bin", "C:\\Downloads\\c.bin", "", 0, 1_700_000_020)
                .unwrap();
            let removed = reopened.clear_finished_downloads();
            assert!(removed >= 1);
            let after_clear = reopened.list_downloads();
            assert_eq!(after_clear.len(), 1);
            assert_eq!(after_clear[0].id, active_id);
            assert!(kept.exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_old_database_without_losing_existing_data() {
        let (dir, db_path) = temp_db("migration");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE history(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at INTEGER NOT NULL);
                 CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
                 CREATE TABLE site_settings(host TEXT PRIMARY KEY, shields INTEGER NOT NULL DEFAULT 1);
                 CREATE TABLE kv_store(key TEXT PRIMARY KEY, val TEXT NOT NULL);
                 INSERT INTO history(url,title,visited_at) VALUES('https://example.com','Example',1700000000);
                 INSERT INTO bookmarks(url,title,created_at) VALUES('https://example.com','Example',1700000000);
                 INSERT INTO kv_store(key,val) VALUES('settings','{\"profile_name\":\"Legacy\"}');",
            )
            .unwrap();
        }
        {
            let store = Storage::open(&db_path).unwrap();
            assert_eq!(store.list_history(10).len(), 1);
            assert_eq!(store.list_bookmarks().len(), 1);
            assert_eq!(store.load_settings().profile_name, "Legacy");
            assert!(store.list_downloads().is_empty());
            let id = store
                .insert_download("https://example.com/x", "x", "C:\\Downloads\\x", "", 1, 1700000001)
                .unwrap();
            assert_eq!(id, 1);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
