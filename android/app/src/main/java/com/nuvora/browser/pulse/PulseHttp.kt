package com.nuvora.browser.pulse

import com.nuvora.browser.BuildConfig
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL

sealed class PulseFetchResult {
    data class Ok(val body: String) : PulseFetchResult()
    data class HttpError(val statusCode: Int) : PulseFetchResult()
    object NetworkError : PulseFetchResult()
    object InvalidUrl : PulseFetchResult()
}

object PulseHttp {
    fun fetch(rawUrl: String, accept: String): PulseFetchResult {
        val cleanUrl = rawUrl.trim()
        if (!PulsePolicy.isSafeHttpsUrl(cleanUrl)) return PulseFetchResult.InvalidUrl
        var connection: HttpURLConnection? = null
        return try {
            val url = URL(cleanUrl)
            if (!url.protocol.equals("https", ignoreCase = true)) return PulseFetchResult.InvalidUrl
            connection = (url.openConnection() as? HttpURLConnection)?.apply {
                connectTimeout = 10_000
                readTimeout = 15_000
                instanceFollowRedirects = true
                requestMethod = "GET"
                setRequestProperty(
                    "User-Agent",
                    "NuvoraMobile/${BuildConfig.VERSION_NAME} (+https://github.com/detonnn/Nuvora)"
                )
                setRequestProperty("Accept", accept)
            } ?: return PulseFetchResult.InvalidUrl
            val code = connection.responseCode
            if (!connection.url.protocol.equals("https", ignoreCase = true)) {
                return PulseFetchResult.InvalidUrl
            }
            if (code !in 200..299) return PulseFetchResult.HttpError(code)

            val buffer = ByteArrayOutputStream()
            connection.inputStream.use { input ->
                val chunk = ByteArray(8 * 1024)
                var total = 0
                while (true) {
                    val read = input.read(chunk)
                    if (read <= 0) break
                    total += read
                    if (total > PulsePolicy.MAX_RESPONSE_BYTES) {
                        return PulseFetchResult.HttpError(413)
                    }
                    buffer.write(chunk, 0, read)
                }
            }
            PulseFetchResult.Ok(buffer.toString(Charsets.UTF_8.name()))
        } catch (_: Exception) {
            PulseFetchResult.NetworkError
        } finally {
            connection?.disconnect()
        }
    }
}

class PulseHttpSource(
    private val feedUrl: String,
    private val releasesApiUrl: String,
) : PulseSource {
    override fun fetchFeed(): PulseSourceResult {
        val url = feedUrl.trim()
        if (url.isEmpty()) return PulseSourceResult.NotConfigured
        val body = (PulseHttp.fetch(url, "application/json") as? PulseFetchResult.Ok)?.body
            ?: return PulseSourceResult.Failed
        val items = PulseFeedParser.parseFeed(body) ?: return PulseSourceResult.Failed
        return PulseSourceResult.Parsed(items)
    }

    override fun fetchLatestRelease(
        installedVersion: String,
        nowEpochSeconds: Long,
    ): PulseSourceResult {
        val url = releasesApiUrl.trim()
        if (url.isEmpty()) return PulseSourceResult.NotConfigured
        val body = (PulseHttp.fetch(url, "application/vnd.github+json") as? PulseFetchResult.Ok)?.body
            ?: return PulseSourceResult.Failed
        return when (
            val result = PulseFeedParser.parseLatestRelease(body, installedVersion, nowEpochSeconds)
        ) {
            is PulseReleaseResult.Update -> PulseSourceResult.Parsed(listOf(result.item))
            PulseReleaseResult.NoUpdate -> PulseSourceResult.Parsed(emptyList())
            PulseReleaseResult.Invalid -> PulseSourceResult.Failed
        }
    }
}
