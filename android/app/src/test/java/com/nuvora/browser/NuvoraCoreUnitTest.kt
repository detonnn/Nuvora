package com.nuvora.browser

import com.nuvora.browser.core.AdblockEngine
import com.nuvora.browser.core.SuggestionEngine
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.downloads.DownloadController
import com.nuvora.browser.model.AppSettings
import com.nuvora.browser.model.BookmarkItem
import com.nuvora.browser.model.HistoryItem
import com.nuvora.browser.storage.NuvoraDatabase
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class NuvoraCoreUnitTest {

    @Test
    fun omnibox_resolves_urls_search_and_internal_routes_with_rust_parity() {
        assertEquals("https://example.com/", UrlPolicy.resolveInput("example.com"))
        assertEquals("https://rust-lang.org/learn", UrlPolicy.resolveInput("https://rust-lang.org/learn"))
        assertEquals("http://localhost:3000/", UrlPolicy.resolveInput("localhost:3000"))
        assertEquals("about:blank", UrlPolicy.resolveInput("about:blank"))
        assertEquals(UrlPolicy.SETTINGS_URL, UrlPolicy.resolveInput("nuvora://settings"))
        assertEquals(UrlPolicy.HISTORY_URL, UrlPolicy.resolveInput("brows://history"))
        assertEquals(UrlPolicy.DOWNLOADS_URL, UrlPolicy.resolveInput("nuvora://downloads"))
        assertEquals(UrlPolicy.HOME_URL, UrlPolicy.resolveInput("   "))

        assertEquals(
            "https://www.google.com/search?q=rust+browser",
            UrlPolicy.resolveInput("rust browser", "google")
        )
        assertEquals(
            "https://duckduckgo.com/?q=nuvora",
            UrlPolicy.resolveInput("nuvora", "duckduckgo")
        )
    }

    @Test
    fun omnibox_neutralizes_dangerous_javascript_and_file_schemes() {
        val jsResolved = UrlPolicy.resolveInput("javascript:alert(1)", "google")
        assertTrue(jsResolved.startsWith("https://www.google.com/search?q="))

        val evalJs = UrlPolicy.evaluateNavigation("javascript:alert(1)", stripTracking = true, httpsUpgrade = true)
        assertTrue(evalJs is UrlPolicy.NavigationDecision.Blocked)

        val evalFile = UrlPolicy.evaluateNavigation("file:///etc/passwd", stripTracking = true, httpsUpgrade = true)
        assertTrue(evalFile is UrlPolicy.NavigationDecision.Blocked)
    }

    @Test
    fun tracking_sanitizer_strips_utm_and_click_ids_preserving_clean_params_and_fragments() {
        assertEquals(
            "https://shop.com/item?id=42",
            UrlPolicy.sanitizeTrackingParams(
                "https://shop.com/item?id=42&utm_source=fb&utm_medium=ad&fbclid=abc&gclid=x"
            )
        )
        assertEquals(
            "https://a.com/p#top",
            UrlPolicy.sanitizeTrackingParams("https://a.com/p?utm_campaign=z#top")
        )
        assertEquals(
            "https://a.com/?q=1",
            UrlPolicy.sanitizeTrackingParams("https://a.com/?UTM_Source=x&q=1")
        )
        val clean = "https://a.com/search?q=rust%20lang&page=2"
        assertEquals(clean, UrlPolicy.sanitizeTrackingParams(clean))
    }

    @Test
    fun https_upgrade_upgrades_public_hosts_and_skips_local_lan_hosts() {
        assertEquals("https://example.com/a?b=1", UrlPolicy.upgradeHttps("http://example.com/a?b=1"))
        assertEquals("https://example.com/", UrlPolicy.upgradeHttps("https://example.com/"))

        for (local in listOf(
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://192.168.1.1/",
            "http://10.0.0.5:8080/",
            "http://172.16.4.2/",
            "http://printer.local/",
            UrlPolicy.NEWTAB_URL
        )) {
            assertEquals(local, UrlPolicy.upgradeHttps(local))
        }
    }

    @Test
    fun adblock_engine_blocks_ads_respects_third_party_and_preserves_video_streams() {
        val filtersFile = File("../../src/adblock/default_filters.txt")
        val rawFilters = if (filtersFile.isFile) {
            filtersFile.readText()
        } else {
            File("../src/adblock/default_filters.txt").readText()
        }
        val engine = AdblockEngine.fromFilterList(rawFilters)

        assertTrue(
            engine.shouldBlock(
                "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
                "https://example.com/"
            )
        )
        assertTrue(
            engine.shouldBlock(
                "https://www.youtube.com/api/stats/ads?ver=2",
                "https://m.youtube.com/watch?v=abc"
            )
        )
        assertTrue(
            engine.shouldBlock(
                "https://www.google-analytics.com/analytics.js",
                "https://news.com/"
            )
        )
        // Third-party rule must NOT block first-party visit to google-analytics.com itself
        assertFalse(
            engine.shouldBlock(
                "https://www.google-analytics.com/analytics.js",
                "https://google-analytics.com/"
            )
        )
        // Must NOT block real YouTube video streams or thumbnails
        assertFalse(
            engine.shouldBlock(
                "https://rr3---sn-npoe7nez.googlevideo.com/videoplayback?expire=123",
                "https://m.youtube.com/watch?v=abc"
            )
        )
        assertFalse(
            engine.shouldBlock(
                "https://i.ytimg.com/vi/abc/hqdefault.jpg",
                "https://m.youtube.com/"
            )
        )

        val mobileYtCss = engine.cosmeticCssForUrl("https://m.youtube.com/watch?v=abc")
        assertTrue(mobileYtCss.contains("ytm-promoted-video-renderer"))
        assertTrue(mobileYtCss.contains(".adsbygoogle"))
    }

    @Test
    fun suggestion_engine_matches_quick_actions_bookmarks_popular_sites_and_history() {
        val suggest = SuggestionEngine()
        val cfg = AppSettings()
        val bookmarks = listOf(
            BookmarkItem(1L, "https://github.com/detonnn/Nuvora", "Nuvora GitHub")
        )
        val history = listOf(
            HistoryItem(1L, "https://doc.rust-lang.org/book/", "The Rust Book", 1700000000L)
        )

        val items = suggest.buildSuggestions(
            rawQuery = "nuvora",
            settings = cfg,
            bookmarksSearch = { q, _ -> bookmarks.filter { it.title.lowercase().contains(q) } },
            historySearchDistinct = { _, _ -> emptyList() }
        )
        assertEquals("search", items.first().kind)
        assertTrue(items.any { it.kind == "bookmark" && it.title == "Nuvora GitHub" })

        val quickCmds = suggest.buildSuggestions(
            rawQuery = "pengaturan",
            settings = cfg,
            bookmarksSearch = { _, _ -> emptyList() },
            historySearchDistinct = { _, _ -> emptyList() }
        )
        assertTrue(quickCmds.any { it.kind == "command" && it.command == "open:settings" })

        val histMatch = suggest.buildSuggestions(
            rawQuery = "rust",
            settings = cfg,
            bookmarksSearch = { _, _ -> emptyList() },
            historySearchDistinct = { q, _ -> history.filter { it.title.lowercase().contains(q) } }
        )
        assertTrue(histMatch.any { it.kind == "history" && it.title == "The Rust Book" })
    }

    @Test
    fun netscape_html_parser_and_download_validation_work_safely() {
        val html = """
            <!DOCTYPE NETSCAPE-Bookmark-file-1>
            <DL><p>
                <DT><A HREF="https://news.ycombinator.com/" ADD_DATE="1">Hacker &amp; News</A>
                <DT><A HREF="javascript:alert(1)">Bad</A>
                <DT><A HREF="https://developer.mozilla.org/">MDN Docs</A>
            </DL><p>
        """.trimIndent()
        val parsed = NuvoraDatabase.parseNetscapeBookmarksHtml(html)
        assertEquals(2, parsed.size)
        assertEquals("Hacker & News", parsed[0].second)
        assertEquals("https://developer.mozilla.org/", parsed[1].first)

        assertTrue(UrlPolicy.isValidDownloadUrl("https://example.com/archive.zip"))
        assertFalse(UrlPolicy.isValidDownloadUrl("file:///sdcard/secret.txt"))
        assertFalse(UrlPolicy.isValidDownloadUrl("javascript:evil()"))
        assertFalse(UrlPolicy.isValidDownloadUrl("blob:https://example.com/123"))
        assertFalse(UrlPolicy.isValidDownloadUrl("data:text/plain;base64,SGVsbG8="))
        assertEquals("my_report.pdf", DownloadController.sanitizeFileName("../my/report.pdf"))
    }

    @Test
    fun handles_adtech_unescaped_pipe_and_brace_urls_and_live_shields_disable() {
        val engine = AdblockEngine.fromFilterList("||doubleclick.net^\n##.ad-slot")

        // Ad-tech pixels frequently include unescaped '|', '^', '{', '}' characters in query strings
        assertTrue(
            engine.shouldBlock(
                "https://ad.doubleclick.net/ddm/ad/N123.site/B456;sz=300x250;ord=123|456;dc_lat={LAT}?",
                "https://news.example.com/article?cat=tech|mobile"
            )
        )
        assertEquals(
            "https://news.example.com/article?cat=tech|mobile",
            UrlPolicy.upgradeHttps("http://news.example.com/article?cat=tech|mobile")
        )

        // Toggling Nuvora Shields OFF must emit a cleanup script that removes #nv-mobile-cosmetic
        val disableScript = engine.buildShieldInjectionScript("https://news.example.com/", shieldsEnabled = false)
        assertTrue(disableScript.contains("getElementById('nv-mobile-cosmetic')"))
        assertTrue(disableScript.contains(".remove()"))

        // Top-level data: and blob: navigations must be blocked or turned into safe searches
        val evalData = UrlPolicy.evaluateNavigation("data:text/html,<script>alert(1)</script>", true, true)
        assertTrue(evalData is UrlPolicy.NavigationDecision.Blocked)
    }
}
