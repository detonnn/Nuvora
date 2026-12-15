package com.nuvora.browser.core

import com.nuvora.browser.model.AppSettings
import com.nuvora.browser.model.BookmarkItem
import com.nuvora.browser.model.HistoryItem
import com.nuvora.browser.model.SuggestionItem
import org.json.JSONArray
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/**
 * Nuvora Mobile Omnibox suggestion engine maintaining 1:1 parity with `src/browser/suggest.rs`.
 *
 * Combines:
 * 1. Direct URL navigation or primary Search row
 * 2. Quick Actions (English & Indonesian triggers)
 * 3. Saved Bookmarks from SQLite
 * 4. Curated Popular Sites quick-match
 * 5. Distinct recent Browsing History from SQLite
 * 6. Non-blocking live search keyword suggestions (Google & DuckDuckGo), disabled in Private tabs
 */
class SuggestionEngine {
    private data class QuickCommand(
        val triggers: List<String>,
        val title: String,
        val subtitle: String,
        val command: String,
    )

    private data class PopularSite(
        val name: String,
        val url: String,
        val aliases: List<String>,
    )

    private val liveCache = ConcurrentHashMap<String, List<String>>()
    private val inflight = ConcurrentHashMap.newKeySet<String>()
    private val executor = Executors.newFixedThreadPool(2)

    fun buildSuggestions(
        rawQuery: String,
        settings: AppSettings,
        bookmarksSearch: (String, Int) -> List<BookmarkItem>,
        historySearchDistinct: (String, Int) -> List<HistoryItem>,
    ): List<SuggestionItem> {
        if (!settings.autocomplete) return emptyList()

        val q = rawQuery.trim()
        val qLow = q.lowercase()
        val engLabel = UrlPolicy.engineDisplayName(settings.searchEngine)
        val out = ArrayList<SuggestionItem>(8)
        val seenUrls = HashSet<String>()
        val seenQueries = HashSet<String>()

        if (q.isEmpty()) {
            if (settings.acBookmarks) {
                for (b in bookmarksSearch("", 3)) {
                    if (seenUrls.add(b.url)) {
                        out.add(
                            SuggestionItem(
                                kind = "bookmark",
                                title = b.title.ifEmpty { b.url },
                                subtitle = "Bookmark • ${b.url}",
                                value = b.url,
                            )
                        )
                    }
                }
            }
            if (settings.acHistory && out.size < 4) {
                for (h in historySearchDistinct("", 4 - out.size)) {
                    if (seenUrls.add(h.url)) {
                        out.add(
                            SuggestionItem(
                                kind = "history",
                                title = h.title.ifEmpty { h.url },
                                subtitle = h.url,
                                value = h.url,
                            )
                        )
                    }
                }
            }
            if (settings.acQuickCmds) {
                for (qc in QUICK_COMMANDS.take(3)) {
                    if (out.size >= 7) break
                    out.add(
                        SuggestionItem(
                            kind = "command",
                            title = qc.title,
                            subtitle = qc.subtitle,
                            value = qc.title,
                            command = qc.command,
                        )
                    )
                }
            }
            return out
        }

        // 1. Primary direct row (URL vs search query)
        if (UrlPolicy.looksLikeUrl(q)) {
            val resolved = UrlPolicy.resolveInput(q, settings.searchEngine)
            seenUrls.add(resolved)
            out.add(
                SuggestionItem(
                    kind = "site",
                    title = q,
                    subtitle = "Open $resolved",
                    value = resolved,
                )
            )
        } else {
            seenQueries.add(qLow)
            out.add(
                SuggestionItem(
                    kind = "search",
                    title = q,
                    subtitle = "Search with $engLabel",
                    value = q,
                )
            )
        }

        // 2. Quick Actions
        if (settings.acQuickCmds && qLow.length >= 2) {
            for (qc in QUICK_COMMANDS) {
                val matches = qc.triggers.any { it.startsWith(qLow) || qLow.startsWith(it) } ||
                    qc.title.lowercase().contains(qLow)
                if (matches) {
                    out.add(
                        SuggestionItem(
                            kind = "command",
                            title = qc.title,
                            subtitle = qc.subtitle,
                            value = qc.title,
                            command = qc.command,
                        )
                    )
                    if (out.size >= 3) break
                }
            }
        }

        // 3. Saved Bookmarks
        if (settings.acBookmarks) {
            for (b in bookmarksSearch(qLow, 2)) {
                if (seenUrls.add(b.url)) {
                    out.add(
                        SuggestionItem(
                            kind = "bookmark",
                            title = b.title.ifEmpty { b.url },
                            subtitle = "Bookmark • ${b.url}",
                            value = b.url,
                        )
                    )
                }
            }
        }

        // 4. Popular Sites Quick-Match
        if (settings.acQuickCmds && qLow.length >= 2) {
            for (site in POPULAR_SITES) {
                if (out.size >= 6) break
                val matched = site.name.lowercase().startsWith(qLow) ||
                    site.aliases.any { it.startsWith(qLow) }
                if (matched && seenUrls.add(site.url)) {
                    out.add(
                        SuggestionItem(
                            kind = "site",
                            title = site.name,
                            subtitle = site.url,
                            value = site.url,
                        )
                    )
                }
            }
        }

        // 5. Matching Browsing History
        if (settings.acHistory && out.size < 7) {
            for (h in historySearchDistinct(qLow, 2)) {
                if (out.size >= 7) break
                if (seenUrls.add(h.url)) {
                    out.add(
                        SuggestionItem(
                            kind = "history",
                            title = h.title.ifEmpty { h.url },
                            subtitle = h.url,
                            value = h.url,
                        )
                    )
                }
            }
        }

        // 6. Live Search Autocomplete keywords from cache
        val cacheKey = "${settings.searchEngine.lowercase()}:$qLow"
        liveCache[cacheKey]?.let { keywords ->
            for (kw in keywords) {
                if (out.size >= 8) break
                if (seenQueries.add(kw.lowercase())) {
                    out.add(
                        SuggestionItem(
                            kind = "search",
                            title = kw,
                            subtitle = "Search with $engLabel",
                            value = kw,
                        )
                    )
                }
            }
        }

        return out.take(8)
    }

    fun triggerLiveFetchIfNeeded(
        rawQuery: String,
        engine: String,
        isPrivateMode: Boolean,
        autocompleteEnabled: Boolean,
        onReady: (String) -> Unit,
    ) {
        if (isPrivateMode || !autocompleteEnabled) return
        val q = rawQuery.trim()
        val qLow = q.lowercase()
        if (qLow.length < 2 || qLow.contains("://")) return

        val cacheKey = "${engine.lowercase()}:$qLow"
        if (liveCache.containsKey(cacheKey)) return
        if (!inflight.add(cacheKey)) return

        executor.execute {
            try {
                val fetched = fetchRemoteKeywords(q, engine)
                if (liveCache.size > 256) {
                    liveCache.clear()
                }
                liveCache[cacheKey] = fetched
                if (fetched.isNotEmpty()) {
                    onReady(q)
                }
            } finally {
                inflight.remove(cacheKey)
            }
        }
    }

    fun shutdown() {
        executor.shutdownNow()
    }

    private fun fetchRemoteKeywords(query: String, engine: String): List<String> {
        val encoded = try {
            URLEncoder.encode(query, "UTF-8")
        } catch (_: Exception) {
            return emptyList()
        }

        if (engine == "duckduckgo" || engine == "brave") {
            val ddgUrl = "https://duckduckgo.com/ac/?q=$encoded&type=list"
            parseSuggestionListResponse(httpGetText(ddgUrl))?.let {
                if (it.isNotEmpty()) return it
            }
        }

        val googleUrl = "https://suggestqueries.google.com/complete/search?client=firefox&q=$encoded"
        return parseSuggestionListResponse(httpGetText(googleUrl)).orEmpty()
    }

    private fun httpGetText(endpoint: String): String? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(endpoint).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 1400
                readTimeout = 1400
                setRequestProperty("User-Agent", "Mozilla/5.0 (Linux; Android 14) Nuvora/1.0")
            }
            if (conn.responseCode in 200..299) {
                conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            } else {
                null
            }
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    companion object {
        internal fun parseSuggestionListResponse(rawJson: String?): List<String>? {
            if (rawJson.isNullOrBlank()) return null
            return try {
                val root = JSONArray(rawJson)
                if (root.length() < 2) return emptyList()
                val arr = root.optJSONArray(1) ?: return emptyList()
                val out = ArrayList<String>()
                for (i in 0 until arr.length()) {
                    val item = arr.optString(i).trim()
                    if (item.isNotEmpty()) {
                        out.add(item)
                        if (out.size >= 6) break
                    }
                }
                out
            } catch (_: Exception) {
                null
            }
        }

        private val QUICK_COMMANDS = listOf(
            QuickCommand(
                triggers = listOf("settings", "pengaturan", "setelan", "theme", "tema", "shield", "adblock", "default"),
                title = "Open Nuvora Settings",
                subtitle = "Quick Action • Appearance, Shields & default browser",
                command = "open:settings",
            ),
            QuickCommand(
                triggers = listOf("history", "riwayat", "recent"),
                title = "Open Browsing History",
                subtitle = "Quick Action • View or search visited sites",
                command = "open:history",
            ),
            QuickCommand(
                triggers = listOf("bookmarks", "bookmark", "favorit", "saved"),
                title = "Open Bookmarks",
                subtitle = "Quick Action • Manage saved sites",
                command = "open:bookmarks",
            ),
            QuickCommand(
                triggers = listOf("private", "incognito", "inprivate", "samaran"),
                title = "New Private Tab",
                subtitle = "Quick Action • Browse without saving history",
                command = "newp",
            ),
            QuickCommand(
                triggers = listOf("downloads", "download", "unduhan"),
                title = "Open Downloads",
                subtitle = "Quick Action • View downloaded files",
                command = "open:downloads",
            ),
            QuickCommand(
                triggers = listOf("clear", "delete history", "hapus riwayat", "bersihkan"),
                title = "Clear Browsing Data",
                subtitle = "Quick Action • Clear history, cache & cookies",
                command = "clear:data",
            ),
        )

        private val POPULAR_SITES = listOf(
            PopularSite("YouTube", "https://www.youtube.com/", listOf("youtube", "yt", "video")),
            PopularSite("Google", "https://www.google.com/", listOf("google")),
            PopularSite("GitHub", "https://github.com/", listOf("github", "git")),
            PopularSite("WhatsApp Web", "https://web.whatsapp.com/", listOf("whatsapp", "wa")),
            PopularSite("Gmail", "https://mail.google.com/", listOf("gmail", "email", "mail")),
            PopularSite("ChatGPT", "https://chatgpt.com/", listOf("chatgpt", "openai", "gpt")),
            PopularSite("Gemini", "https://gemini.google.com/", listOf("gemini")),
            PopularSite("Claude", "https://claude.ai/", listOf("claude")),
            PopularSite("Reddit", "https://www.reddit.com/", listOf("reddit")),
            PopularSite("Wikipedia", "https://www.wikipedia.org/", listOf("wikipedia", "wiki")),
            PopularSite("X (Twitter)", "https://x.com/", listOf("twitter", "x.com")),
            PopularSite("Instagram", "https://www.instagram.com/", listOf("instagram", "ig")),
            PopularSite("Tokopedia", "https://www.tokopedia.com/", listOf("tokopedia", "tokped")),
            PopularSite("Shopee", "https://shopee.co.id/", listOf("shopee")),
            PopularSite("Spotify", "https://open.spotify.com/", listOf("spotify", "music")),
            PopularSite("Netflix", "https://www.netflix.com/", listOf("netflix")),
        )
    }
}
