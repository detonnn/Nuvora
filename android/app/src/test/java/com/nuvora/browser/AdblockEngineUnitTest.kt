package com.nuvora.browser

import com.nuvora.browser.core.AdblockEngine
import com.nuvora.browser.core.AdblockEngine.ResourceType
import com.nuvora.browser.core.FilterListStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class AdblockEngineUnitTest {

    private fun bundledEngine(): AdblockEngine {
        val candidates = listOf(
            File("../../src/adblock/default_filters.txt"),
            File("../src/adblock/default_filters.txt"),
        )
        val raw = candidates.first { it.isFile }.readText()
        return AdblockEngine.fromFilterList(raw)
    }

    @Test
    fun blocks_ads_and_trackers_but_keeps_first_party_requests() {
        val engine = bundledEngine()

        assertTrue(engine.shouldBlock("https://ad.doubleclick.net/ddm/ad/N1", "https://news.example/article"))
        assertTrue(engine.shouldBlock("https://www.google-analytics.com/analytics.js", "https://news.example/"))
        assertFalse(engine.shouldBlock("https://www.google-analytics.com/analytics.js", "https://google-analytics.com/"))

        assertFalse(engine.shouldBlock("https://example.com/app.js", "https://example.com/"))
        assertFalse(engine.shouldBlock("https://pagead2.googlesyndication.com/x", "https://x/", isMainFrame = true))
    }

    @Test
    fun exception_rules_win_over_block_rules() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||ads.example.com^
            ||tracker.example.net^${'$'}third-party
            @@||ads.example.com/allowed.js
            """.trimIndent()
        )

        assertTrue(engine.shouldBlock("https://ads.example.com/banner.js", "https://news.example/"))
        assertFalse(engine.shouldBlock("https://ads.example.com/allowed.js", "https://news.example/"))
        assertTrue(engine.shouldBlock("https://tracker.example.net/p.gif", "https://news.example/"))
        assertFalse(engine.shouldBlock("https://tracker.example.net/p.gif", "https://tracker.example.net/"))
    }

    @Test
    fun third_party_and_resource_type_options_are_scoped() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||cdn.example.com^${'$'}third-party,script
            ||img.example.com^${'$'}image
            ||exact.example.org^${'$'}~third-party
            """.trimIndent()
        )

        assertTrue(
            engine.shouldBlock(
                "https://cdn.example.com/a.js",
                "https://site.example/",
                resourceType = ResourceType.SCRIPT,
            )
        )
        // Type constraint must not be applied when the caller cannot classify it.
        assertFalse(engine.shouldBlock("https://cdn.example.com/a.js", "https://site.example/"))
        assertFalse(
            engine.shouldBlock(
                "https://cdn.example.com/a.css",
                "https://site.example/",
                resourceType = ResourceType.STYLESHEET,
            )
        )
        assertFalse(engine.shouldBlock("https://cdn.example.com/a.js", "https://cdn.example.com/", resourceType = ResourceType.SCRIPT))

        assertTrue(engine.shouldBlock("https://img.example.com/a.png", "https://site.example/", resourceType = ResourceType.IMAGE))
        assertFalse(engine.shouldBlock("https://img.example.com/a.png", "https://site.example/", resourceType = ResourceType.SCRIPT))

        assertFalse(engine.shouldBlock("https://exact.example.org/a.js", "https://site.example/", resourceType = ResourceType.SCRIPT))
        assertTrue(engine.shouldBlock("https://exact.example.org/a.js", "https://exact.example.org/", resourceType = ResourceType.SCRIPT))
    }

    @Test
    fun domain_option_include_and_exclude_are_respected() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||metrics.example.com^${'$'}domain=shop.example|~vip.shop.example
            """.trimIndent()
        )

        assertTrue(engine.shouldBlock("https://metrics.example.com/t", "https://shop.example/"))
        assertFalse(engine.shouldBlock("https://metrics.example.com/t", "https://vip.shop.example/"))
        assertFalse(engine.shouldBlock("https://metrics.example.com/t", "https://other.example/"))
    }

    @Test
    fun wildcard_and_separator_paths_match_without_regex_fallback() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||cdn.example.com/ads/*/banner
            ||api.example.com/track^
            """.trimIndent()
        )

        assertTrue(engine.shouldBlock("https://cdn.example.com/ads/300x250/banner.png", "https://site.example/"))
        assertFalse(engine.shouldBlock("https://cdn.example.com/ads/300x250/logo.png", "https://site.example/"))
        assertTrue(engine.shouldBlock("https://api.example.com/track?id=1", "https://site.example/"))
        assertFalse(engine.shouldBlock("https://api.example.com/tracking?id=1", "https://site.example/"))
    }

    @Test
    fun cosmetic_rules_apply_domain_scoping_and_exceptions() {
        val engine = AdblockEngine.fromFilterList(
            """
            ##.generic-ad
            shop.example##.shop-ad
            shop.example#@#.generic-ad
            """.trimIndent()
        )

        val shopCss = engine.cosmeticCssForUrl("https://shop.example/item")
        assertTrue(shopCss.contains(".shop-ad"))
        assertFalse(shopCss.contains(".generic-ad"))

        val otherCss = engine.cosmeticCssForUrl("https://news.example/")
        assertTrue(otherCss.contains(".generic-ad"))
        assertFalse(otherCss.contains(".shop-ad"))
    }

    @Test
    fun document_allowlist_and_elemhide_options_disable_shields_for_site() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||ads.example.com^
            ##.generic-ad
            @@||trusted.example^${'$'}document
            @@||clean.example^${'$'}elemhide
            """.trimIndent()
        )

        assertFalse(engine.shouldBlock("https://ads.example.com/x", "https://trusted.example/"))
        assertEquals("", engine.cosmeticCssForUrl("https://trusted.example/"))
        assertEquals("", engine.cosmeticCssForUrl("https://clean.example/"))
        assertTrue(engine.shouldBlock("https://ads.example.com/x", "https://other.example/"))
    }

    @Test
    fun unsupported_or_malformed_rules_are_skipped_not_approximated() {
        val engine = AdblockEngine.fromFilterList(
            """
            ||csp.example.com^${'$'}csp=script-src 'none'
            ||param.example.com^${'$'}removeparam=utm_source
            |https://plain.example.com/ad.js
            ||wild*.example.com^
            """.trimIndent()
        )

        assertFalse(engine.shouldBlock("https://csp.example.com/a.js", "https://site.example/"))
        assertFalse(engine.shouldBlock("https://param.example.com/a.js", "https://site.example/"))
        assertFalse(engine.shouldBlock("https://plain.example.com/ad.js", "https://site.example/"))
        assertFalse(engine.shouldBlock("https://wildcard.example.com/a.js", "https://site.example/"))
        assertFalse(engine.hasUsableRules())
    }

    @Test
    fun youtube_playback_thumbnails_signin_and_ads_are_handled_honestly() {
        val engine = bundledEngine()

        // Playback transport and thumbnails must survive.
        assertFalse(
            engine.shouldBlock(
                "https://rr3---sn-npoe7nez.googlevideo.com/videoplayback?expire=1",
                "https://m.youtube.com/watch?v=abc",
                resourceType = ResourceType.MEDIA,
            )
        )
        assertFalse(
            engine.shouldBlock(
                "https://i.ytimg.com/vi/abc/hqdefault.jpg",
                "https://m.youtube.com/",
                resourceType = ResourceType.IMAGE,
            )
        )
        assertFalse(engine.shouldBlock("https://accounts.google.com/signin/v2", "https://m.youtube.com/"))
        assertFalse(engine.shouldBlock("https://www.google.com/recaptcha/api.js", "https://m.youtube.com/"))

        // Ad telemetry endpoints are still blocked.
        assertTrue(engine.shouldBlock("https://www.youtube.com/api/stats/ads?ver=2", "https://m.youtube.com/watch?v=abc"))

        // Cosmetic rules hide ad slots that are rendered inside the page.
        val css = engine.cosmeticCssForUrl("https://m.youtube.com/watch?v=abc")
        assertTrue(css.contains("ytm-promoted-video-renderer"))
        assertTrue(css.contains("ytm-ad-slot-renderer"))
    }

    @Test
    fun remote_cache_validation_rejects_oversized_or_unparseable_payloads() {
        assertFalse(FilterListStore.isValidCache(""))
        assertFalse(FilterListStore.isValidCache("! only comments\n"))
        assertFalse(FilterListStore.isValidCache((1..50).joinToString("\n") { "||ads$it.example^" }))

        val sanitized = FilterListStore.sanitizeRemote(
            """
            ! comment
            [Adblock Plus 2.0]
            ||ads.example^
            @@||safe.example^
            example.com##.ad
            generic-selector-without-domain
            """.trimIndent()
        )
        assertTrue(sanitized.contains("||ads.example^"))
        assertTrue(sanitized.contains("@@||safe.example^"))
        assertTrue(sanitized.contains("example.com##.ad"))
        assertFalse(sanitized.contains("generic-selector-without-domain"))
        assertFalse(sanitized.contains("[Adblock Plus 2.0]"))
    }
}
