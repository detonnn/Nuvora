package com.nuvora.browser

import com.nuvora.browser.core.AdblockEngine
import org.junit.Test
import java.io.File

class AdblockPerfProbe {
    @Test
    fun probe() {
        val filtersFile = File("../../src/adblock/default_filters.txt")
        val raw = if (filtersFile.isFile) filtersFile.readText() else File("../src/adblock/default_filters.txt").readText()
        val engine = AdblockEngine.fromFilterList(raw)
        val requests = listOf(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://www.google-analytics.com/analytics.js",
            "https://rr3---sn-npoe7nez.googlevideo.com/videoplayback?expire=123",
            "https://i.ytimg.com/vi/abc/hqdefault.jpg",
            "https://example.com/assets/app.js",
            "https://news.example.com/article/42",
            "https://cdn.example.com/style.css",
            "https://connect.facebook.net/en_US/fbevents.js",
        )
        val page = "https://news.example.com/article"
        // Warm up
        repeat(2_000) { i -> engine.shouldBlock(requests[i % requests.size], page) }
        val start = System.nanoTime()
        repeat(20_000) { i -> engine.shouldBlock(requests[i % requests.size], page) }
        val elapsedMs = (System.nanoTime() - start) / 1_000_000.0
        println("ADBLOCK_PROBE_MS=$elapsedMs")
    }
}
