//! SQLite: history, bookmarks, pengaturan Shields per-situs.
use rusqlite::{params, Connection};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT, visited_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS bookmarks(id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS site_settings(host TEXT PRIMARY KEY, shields INTEGER NOT NULL DEFAULT 1);
";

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

    pub fn add_history(&self, url: &str, title: &str) -> rusqlite::Result<()> {
        self.conn
            .execute(
                "INSERT INTO history(url,title,visited_at) VALUES(?1,?2,strftime('%s','now'))",
                params![url, title],
            )
            .map(|_| ())
    }
}
