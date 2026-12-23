package com.nuvora.browser.storage

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import com.nuvora.browser.model.AppSettings
import com.nuvora.browser.model.BookmarkItem
import com.nuvora.browser.model.DownloadRecord
import com.nuvora.browser.model.HistoryItem
import org.json.JSONArray
import org.json.JSONObject

/**
 * Persistent SQLite storage layer for Nuvora Mobile (`nuvora_mobile.db`).
 *
 * Independent of UI components. Stores bookmarks, browsing history, browser settings,
 * search engine & onboarding status, open non-private tab session state, and download records.
 * Uses non-destructive schema migrations so user data survives restarts and upgrades.
 */
class NuvoraDatabase(context: Context) :
    SQLiteOpenHelper(context.applicationContext, DB_NAME, null, DB_VERSION) {

    data class PersistedSession(
        val urls: List<String>,
        val activeIndex: Int,
    )

    override fun onCreate(db: SQLiteDatabase) {
        ensureSchema(db)
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        // Non-destructive additive migrations: never drop user tables on upgrade.
        ensureSchema(db)
    }

    private fun ensureSchema(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS history(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL,
                title TEXT NOT NULL DEFAULT '',
                visited_at INTEGER NOT NULL
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_history_visited ON history(visited_at DESC)")

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS bookmarks(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT UNIQUE NOT NULL,
                title TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            )
            """.trimIndent()
        )

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS downloads(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                system_download_id INTEGER NOT NULL DEFAULT -1,
                url TEXT NOT NULL,
                file_name TEXT NOT NULL,
                mime_type TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'pending',
                bytes_total INTEGER NOT NULL DEFAULT -1,
                error_reason TEXT,
                created_at INTEGER NOT NULL
            )
            """.trimIndent()
        )

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS kv_store(
                key TEXT PRIMARY KEY,
                val TEXT NOT NULL
            )
            """.trimIndent()
        )
    }

    @Synchronized
    fun loadSettings(): AppSettings {
        val raw = getKv("settings") ?: return AppSettings()
        return try {
            AppSettings.fromJson(JSONObject(raw))
        } catch (_: Exception) {
            AppSettings()
        }
    }

    @Synchronized
    fun saveSettings(settings: AppSettings) {
        putKv("settings", settings.toJson().toString())
    }

    @Synchronized
    fun incrementTrackersBlocked(delta: Long): Long {
        if (delta <= 0L) return loadSettings().trackersBlocked
        val cur = loadSettings()
        val updated = cur.copy(trackersBlocked = cur.trackersBlocked + delta)
        saveSettings(updated)
        return updated.trackersBlocked
    }

    @Synchronized
    fun saveSession(urls: List<String>, activeIndex: Int) {
        val obj = JSONObject().apply {
            put("urls", JSONArray().apply { urls.forEach { put(it) } })
            put("active_index", activeIndex.coerceAtLeast(0))
        }
        putKv("session_v1", obj.toString())
    }

    @Synchronized
    fun loadSession(): PersistedSession {
        val raw = getKv("session_v1") ?: return PersistedSession(emptyList(), 0)
        return try {
            val obj = JSONObject(raw)
            val arr = obj.optJSONArray("urls") ?: JSONArray()
            val list = ArrayList<String>(arr.length())
            for (i in 0 until arr.length()) {
                val u = arr.optString(i).trim()
                if (u.isNotEmpty()) list.add(u)
            }
            PersistedSession(list, obj.optInt("active_index", 0).coerceAtLeast(0))
        } catch (_: Exception) {
            PersistedSession(emptyList(), 0)
        }
    }

    // -------------------------------------------------------------------------
    // Bookmarks (Add, Edit, Remove, Toggle, List, Search, HTML Import)
    // -------------------------------------------------------------------------

    @Synchronized
    fun listBookmarks(): List<BookmarkItem> {
        val out = ArrayList<BookmarkItem>()
        readableDatabase.rawQuery(
            "SELECT id, url, title, created_at FROM bookmarks ORDER BY id DESC",
            null
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    BookmarkItem(
                        id = c.getLong(0),
                        url = c.getString(1) ?: "",
                        title = c.getString(2) ?: "",
                        createdAt = c.getLong(3),
                    )
                )
            }
        }
        return out
    }

    @Synchronized
    fun isBookmarked(url: String): Boolean {
        val clean = url.trim()
        if (clean.isEmpty()) return false
        readableDatabase.rawQuery(
            "SELECT 1 FROM bookmarks WHERE url = ? LIMIT 1",
            arrayOf(clean)
        ).use { c ->
            return c.moveToFirst()
        }
    }

    @Synchronized
    fun addOrUpdateBookmarkByUrl(url: String, title: String): BookmarkItem? {
        val cleanUrl = url.trim()
        if (cleanUrl.isEmpty()) return null
        val cleanTitle = title.trim().ifEmpty { cleanUrl }
        val now = System.currentTimeMillis() / 1000L

        val cv = ContentValues().apply {
            put("url", cleanUrl)
            put("title", cleanTitle)
            put("created_at", now)
        }
        writableDatabase.insertWithOnConflict(
            "bookmarks",
            null,
            cv,
            SQLiteDatabase.CONFLICT_REPLACE
        )
        return listBookmarks().firstOrNull { it.url == cleanUrl }
    }

    @Synchronized
    fun updateBookmark(id: Long, title: String, url: String): Boolean {
        val cleanUrl = url.trim()
        if (cleanUrl.isEmpty()) return false
        val cleanTitle = title.trim().ifEmpty { cleanUrl }
        val cv = ContentValues().apply {
            put("title", cleanTitle)
            put("url", cleanUrl)
        }
        return try {
            writableDatabase.update("bookmarks", cv, "id = ?", arrayOf(id.toString())) > 0
        } catch (_: Exception) {
            false
        }
    }

    @Synchronized
    fun toggleBookmark(url: String, title: String): Boolean {
        val cleanUrl = url.trim()
        if (cleanUrl.isEmpty()) return false
        return if (isBookmarked(cleanUrl)) {
            writableDatabase.delete("bookmarks", "url = ?", arrayOf(cleanUrl))
            false
        } else {
            addOrUpdateBookmarkByUrl(cleanUrl, title)
            true
        }
    }

    @Synchronized
    fun deleteBookmark(id: Long): Boolean {
        return writableDatabase.delete("bookmarks", "id = ?", arrayOf(id.toString())) > 0
    }

    @Synchronized
    fun searchBookmarks(query: String, limit: Int): List<BookmarkItem> {
        val q = query.trim().lowercase()
        val all = listBookmarks()
        if (q.isEmpty()) return all.take(limit)
        return all.filter {
            it.title.lowercase().contains(q) || it.url.lowercase().contains(q)
        }.take(limit)
    }

    @Synchronized
    fun importNetscapeHtml(html: String): Int {
        var imported = 0
        for ((url, title) in parseNetscapeBookmarksHtml(html)) {
            if (!isBookmarked(url)) {
                addOrUpdateBookmarkByUrl(url, title)
                imported++
            }
        }
        return imported
    }

    // -------------------------------------------------------------------------
    // History (Add, List, Search, Remove Item, Clear All)
    // -------------------------------------------------------------------------

    @Synchronized
    fun addHistory(url: String, title: String, isPrivateMode: Boolean) {
        if (isPrivateMode) return
        val cleanUrl = url.trim()
        if (cleanUrl.isEmpty()) return
        val cleanTitle = title.trim().ifEmpty { cleanUrl }
        val now = System.currentTimeMillis() / 1000L

        val cv = ContentValues().apply {
            put("url", cleanUrl)
            put("title", cleanTitle)
            put("visited_at", now)
        }
        writableDatabase.insert("history", null, cv)
    }

    @Synchronized
    fun listHistory(limit: Int = 200): List<HistoryItem> {
        val out = ArrayList<HistoryItem>()
        readableDatabase.rawQuery(
            "SELECT id, url, title, visited_at FROM history ORDER BY id DESC LIMIT ?",
            arrayOf(limit.toString())
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    HistoryItem(
                        id = c.getLong(0),
                        url = c.getString(1) ?: "",
                        title = c.getString(2) ?: "",
                        visitedAt = c.getLong(3),
                    )
                )
            }
        }
        return out
    }

    @Synchronized
    fun searchHistory(query: String, limit: Int = 200): List<HistoryItem> {
        val q = query.trim()
        if (q.isEmpty()) return listHistory(limit)
        val pattern = "%$q%"
        val out = ArrayList<HistoryItem>()
        readableDatabase.rawQuery(
            "SELECT id, url, title, visited_at FROM history WHERE LOWER(title) LIKE LOWER(?) OR LOWER(url) LIKE LOWER(?) ORDER BY id DESC LIMIT ?",
            arrayOf(pattern, pattern, limit.toString())
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    HistoryItem(
                        id = c.getLong(0),
                        url = c.getString(1) ?: "",
                        title = c.getString(2) ?: "",
                        visitedAt = c.getLong(3),
                    )
                )
            }
        }
        return out
    }

    @Synchronized
    fun searchHistoryDistinct(query: String, limit: Int): List<HistoryItem> {
        val q = query.trim().lowercase()
        val recent = listHistory(250)
        val seen = HashSet<String>()
        val out = ArrayList<HistoryItem>()
        for (item in recent) {
            if (!seen.add(item.url)) continue
            if (q.isEmpty() || item.title.lowercase().contains(q) || item.url.lowercase().contains(q)) {
                out.add(item)
                if (out.size >= limit) break
            }
        }
        return out
    }

    @Synchronized
    fun deleteHistory(id: Long): Boolean {
        return writableDatabase.delete("history", "id = ?", arrayOf(id.toString())) > 0
    }

    @Synchronized
    fun clearHistory() {
        writableDatabase.delete("history", null, null)
    }

    // -------------------------------------------------------------------------
    // Downloads Persistence
    // -------------------------------------------------------------------------

    @Synchronized
    fun addDownloadRecord(
        systemDownloadId: Long,
        url: String,
        fileName: String,
        mimeType: String,
        status: String,
        errorReason: String? = null,
    ): Long {
        val now = System.currentTimeMillis() / 1000L
        val cv = ContentValues().apply {
            put("system_download_id", systemDownloadId)
            put("url", url)
            put("file_name", fileName)
            put("mime_type", mimeType)
            put("status", status)
            put("error_reason", errorReason)
            put("created_at", now)
        }
        return writableDatabase.insert("downloads", null, cv)
    }

    @Synchronized
    fun updateDownloadStatus(
        id: Long,
        status: String,
        bytesTotal: Long = -1L,
        errorReason: String? = null,
    ) {
        val cv = ContentValues().apply {
            put("status", status)
            if (bytesTotal >= 0L) put("bytes_total", bytesTotal)
            if (errorReason != null) put("error_reason", errorReason)
        }
        writableDatabase.update("downloads", cv, "id = ?", arrayOf(id.toString()))
    }

    @Synchronized
    fun listDownloadRecords(limit: Int = 100): List<DownloadRecord> {
        val out = ArrayList<DownloadRecord>()
        readableDatabase.rawQuery(
            "SELECT id, system_download_id, url, file_name, mime_type, status, bytes_total, error_reason, created_at FROM downloads ORDER BY id DESC LIMIT ?",
            arrayOf(limit.toString())
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    DownloadRecord(
                        id = c.getLong(0),
                        systemDownloadId = c.getLong(1),
                        url = c.getString(2) ?: "",
                        fileName = c.getString(3) ?: "",
                        mimeType = c.getString(4) ?: "",
                        status = c.getString(5) ?: "pending",
                        bytesTotal = c.getLong(6),
                        errorReason = c.getString(7),
                        createdAt = c.getLong(8),
                    )
                )
            }
        }
        return out
    }

    @Synchronized
    fun deleteDownloadRecord(id: Long): Boolean {
        return writableDatabase.delete("downloads", "id = ?", arrayOf(id.toString())) > 0
    }

    @Synchronized
    fun clearDownloadRecords() {
        writableDatabase.delete("downloads", null, null)
    }

    private fun getKv(key: String): String? {
        readableDatabase.rawQuery(
            "SELECT val FROM kv_store WHERE key = ? LIMIT 1",
            arrayOf(key)
        ).use { c ->
            return if (c.moveToFirst()) c.getString(0) else null
        }
    }

    private fun putKv(key: String, value: String) {
        val cv = ContentValues().apply {
            put("key", key)
            put("val", value)
        }
        writableDatabase.insertWithOnConflict(
            "kv_store",
            null,
            cv,
            SQLiteDatabase.CONFLICT_REPLACE
        )
    }

    companion object {
        private const val DB_NAME = "nuvora_mobile.db"
        private const val DB_VERSION = 1

        fun parseNetscapeBookmarksHtml(html: String): List<Pair<String, String>> {
            val out = ArrayList<Pair<String, String>>()
            val regex = Regex("""<a\s+[^>]*href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>""", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
            for (match in regex.findAll(html)) {
                val url = match.groupValues[1].trim()
                if (!url.startsWith("http://", ignoreCase = true) && !url.startsWith("https://", ignoreCase = true)) {
                    continue
                }
                val rawTitle = match.groupValues[2]
                    .replace(Regex("<[^>]+>"), "")
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .trim()
                out.add(url to rawTitle.ifEmpty { url })
            }
            return out
        }
    }
}
