package com.nuvora.browser.core

import android.content.Context
import android.os.Handler
import android.os.Looper
import com.nuvora.browser.BuildConfig
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/**
 * Background filter-list refresh. Runs at most once every 7 days, downloads only
 * HTTPS sources, caps each response, validates the merged result, and replaces the
 * on-device cache atomically. Any failure leaves the bundled list in place.
 */
class FilterListUpdater(
    private val context: Context,
    private val onFiltersUpdated: (AdblockEngine) -> Unit,
) {
    private val executor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "nuvora-filter-update").apply { isDaemon = true }
    }
    private val mainHandler = Handler(Looper.getMainLooper())
    @Volatile private var stopped = false

    fun updateIfStale() {
        executor.execute {
            try {
                if (stopped) return@execute
                val cache = FilterListStore.cacheFile(context)
                val ageMs = System.currentTimeMillis() - cache.lastModified()
                // A corrupt recent cache must not suppress refresh: validate before trusting its age.
                if (cache.isFile && ageMs in 0..REFRESH_INTERVAL_MS &&
                    FilterListStore.loadCached(context) != null
                ) {
                    return@execute
                }

                val merged = downloadAll() ?: return@execute
                if (stopped) return@execute
                if (!FilterListStore.writeCacheAtomic(cache, merged)) return@execute

                val engine = FilterListStore.loadEngine(context)
                if (!engine.hasUsableRules()) {
                    FilterListStore.clear(context)
                    return@execute
                }
                mainHandler.post { if (!stopped) onFiltersUpdated(engine) }
            } catch (_: Exception) {
                // A filter refresh must never crash or block browsing.
            }
        }
    }

    fun shutdown() {
        stopped = true
        mainHandler.removeCallbacksAndMessages(null)
        // Daemon thread with socket timeouts; never block the main thread on exit.
        executor.shutdownNow()
    }

    private fun downloadAll(): String? {
        val out = StringBuilder()
        var any = false
        for (source in SOURCES) {
            val body = fetch(source) ?: continue
            if (body.isBlank()) continue
            out.append(body).append('\n')
            any = true
        }
        if (!any) return null
        val sanitized = FilterListStore.sanitizeRemote(out.toString())
        return if (FilterListStore.isValidCache(sanitized)) sanitized else null
    }

    private fun fetch(rawUrl: String): String? {
        var connection: HttpURLConnection? = null
        return try {
            val url = URL(rawUrl)
            if (url.protocol != "https") return null
            connection = (url.openConnection() as HttpURLConnection).apply {
                connectTimeout = 10_000
                readTimeout = 15_000
                instanceFollowRedirects = true
                requestMethod = "GET"
                setRequestProperty(
                    "User-Agent",
                    "NuvoraMobile/${BuildConfig.VERSION_NAME} (+https://github.com/detonnn/Nuvora)"
                )
                setRequestProperty("Accept", "text/plain,*/*;q=0.5")
            }
            if (connection.url.protocol != "https") return null
            if (connection.responseCode !in 200..299) return null

            val buffer = ByteArrayOutputStream()
            connection.inputStream.use { input ->
                val chunk = ByteArray(16 * 1024)
                var total = 0
                while (true) {
                    val read = input.read(chunk)
                    if (read <= 0) break
                    total += read
                    if (total > MAX_SOURCE_BYTES) return null
                    buffer.write(chunk, 0, read)
                }
            }
            buffer.toString(Charsets.UTF_8.name())
        } catch (_: Exception) {
            null
        } finally {
            connection?.disconnect()
        }
    }

    companion object {
        private const val REFRESH_INTERVAL_MS = 7L * 24 * 60 * 60 * 1000
        private const val MAX_SOURCE_BYTES = 1_500_000

        private val SOURCES = listOf(
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
            "https://raw.githubusercontent.com/ABPindo/indonesianadblockrules/master/subscriptions/abpindo.txt",
        )
    }
}
