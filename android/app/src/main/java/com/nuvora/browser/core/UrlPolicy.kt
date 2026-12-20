package com.nuvora.browser.core

import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest

/**
 * Portable Nuvora URL policy, Omnibox parser, tracking parameter sanitizer,
 * HTTPS upgrade policy, and safe external scheme validator.
 *
 * Maintains 1:1 behavioral parity with `src/browser/omnibox.rs` and `src/privacy/sanitizer.rs`.
 */
object UrlPolicy {
    const val INTERNAL_ORIGIN = "http://brows.internal"
    const val NEWTAB_URL = "$INTERNAL_ORIGIN/newtab"
    const val SETTINGS_URL = "$INTERNAL_ORIGIN/settings"
    const val HISTORY_URL = "$INTERNAL_ORIGIN/history"
    const val BOOKMARKS_URL = "$INTERNAL_ORIGIN/bookmarks"
    const val DOWNLOADS_URL = "$INTERNAL_ORIGIN/downloads"
    const val HOME_URL = NEWTAB_URL

    const val TRUSTED_UI_ORIGIN = "https://appassets.nuvora.internal"
    const val TRUSTED_UI_HOST = "appassets.nuvora.internal"

    /**
     * Strict exact-origin validation for the local trusted UI WebView.
     * Accepts only HTTPS on the exact asset host (default port 443 / omitted),
     * with no userinfo and a well-formed hierarchical URI.
     */
    fun isTrustedUiUrl(rawUrl: String?): Boolean {
        if (rawUrl.isNullOrEmpty() || rawUrl != rawUrl.trim() || rawUrl.contains('\\')) return false
        val uri = try {
            URI(rawUrl)
        } catch (_: Exception) {
            return false
        }
        if (!uri.isAbsolute || uri.isOpaque) return false
        if (!"https".equals(uri.scheme, ignoreCase = true)) return false
        if (uri.rawUserInfo != null) return false
        val authority = uri.rawAuthority ?: return false
        if (authority.contains('@')) return false
        val host = uri.host?.lowercase() ?: return false
        if (host != TRUSTED_UI_HOST) return false
        val port = uri.port
        if (port != -1 && port != 443) return false
        val expectedAuthority = if (port == 443) "$TRUSTED_UI_HOST:443" else TRUSTED_UI_HOST
        if (!authority.equals(expectedAuthority, ignoreCase = true)) return false
        val path = uri.rawPath
        if (!path.isNullOrEmpty() && !path.startsWith('/')) return false
        return true
    }

    fun constantTimeEquals(a: String?, b: String?): Boolean {
        if (a == null || b == null) return false
        return MessageDigest.isEqual(
            a.toByteArray(StandardCharsets.UTF_8),
            b.toByteArray(StandardCharsets.UTF_8)
        )
    }

    private val TRACKING_PARAMS = setOf(
        "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid",
        "igshid", "mc_cid", "mc_eid", "_ga", "_gl", "_hsenc", "_hsmi", "mkt_tok", "oly_anon_id",
        "oly_enc_id", "vero_id", "ref_src",
    )

    private val SAFE_EXTERNAL_SCHEMES = setOf("mailto", "tel", "sms", "geo", "market")
    private val BLOCKED_DANGEROUS_SCHEMES = setOf("javascript", "vbscript", "file", "content", "jar")

    internal data class ParsedHttpUrl(
        val scheme: String,
        val host: String,
        val pathAndQuery: String,
    )

    sealed class NavigationDecision {
        data class LoadWebUrl(val url: String, val wasModified: Boolean) : NavigationDecision()
        data class OpenInternalPage(val internalUrl: String) : NavigationDecision()
        data class PromptExternalApp(val scheme: String, val rawUri: String) : NavigationDecision()
        data class Blocked(val reason: String) : NavigationDecision()
    }

    /**
     * Forgiving HTTP/HTTPS/WS/WSS parser that handles ad-tech pixels containing unescaped
     * characters (`|`, `{`, `}`, `^`, Unicode) without throwing `URISyntaxException`.
     */
    internal fun parseHttpLikeUrl(raw: String): ParsedHttpUrl? {
        val s = raw.trim()
        val schemeSep = s.indexOf("://")
        if (schemeSep <= 0) return null
        val scheme = s.substring(0, schemeSep).lowercase()
        if (scheme != "http" && scheme != "https" && scheme != "ws" && scheme != "wss") {
            return null
        }
        val rest = s.substring(schemeSep + 3)
        if (rest.isEmpty()) return null

        val pathStart = rest.indexOfAny(charArrayOf('/', '?', '#'))
        val authority = if (pathStart >= 0) rest.substring(0, pathStart) else rest
        if (authority.isEmpty()) return null

        // Strip optional userinfo@
        val hostPort = authority.substringAfterLast('@')
        val host = if (hostPort.startsWith('[')) {
            val closeBracket = hostPort.indexOf(']')
            if (closeBracket < 0) return null
            hostPort.substring(0, closeBracket + 1)
        } else {
            hostPort.substringBefore(':')
        }.lowercase().trimEnd('.')

        if (host.isEmpty() || host.any { it.isWhitespace() }) return null

        val rawTail = if (pathStart >= 0) rest.substring(pathStart) else "/"
        val hashIdx = rawTail.indexOf('#')
        val withoutFragment = if (hashIdx >= 0) rawTail.substring(0, hashIdx) else rawTail
        val normalizedPathAndQuery = when {
            withoutFragment.isEmpty() -> "/"
            withoutFragment.startsWith('?') -> "/$withoutFragment"
            else -> withoutFragment
        }
        return ParsedHttpUrl(scheme = scheme, host = host, pathAndQuery = normalizedPathAndQuery)
    }

    fun isNewTab(url: String?): Boolean {
        if (url.isNullOrBlank()) return true
        val trimmed = url.trim()
        return trimmed == NEWTAB_URL ||
            trimmed == "$INTERNAL_ORIGIN/" ||
            trimmed.startsWith("$NEWTAB_URL?") ||
            trimmed.startsWith("http://brows.newtab") ||
            trimmed.startsWith("brows://newtab") ||
            trimmed.startsWith("nuvora://newtab")
    }

    fun isInternal(url: String?): Boolean {
        if (url.isNullOrBlank()) return true
        val trimmed = url.trim()
        return trimmed.startsWith(INTERNAL_ORIGIN) ||
            trimmed.startsWith(TRUSTED_UI_ORIGIN) ||
            isNewTab(trimmed) ||
            trimmed.startsWith("nuvora://") ||
            trimmed.startsWith("brows://")
    }

    fun searchPrefix(engine: String): String = when (engine.lowercase()) {
        "duckduckgo" -> "https://duckduckgo.com/?q="
        "brave" -> "https://search.brave.com/search?q="
        "bing" -> "https://www.bing.com/search?q="
        else -> "https://www.google.com/search?q="
    }

    fun engineDisplayName(engine: String): String = when (engine.lowercase()) {
        "duckduckgo" -> "DuckDuckGo"
        "brave" -> "Brave Search"
        "bing" -> "Bing"
        else -> "Google"
    }

    fun looksLikeUrl(raw: String): Boolean {
        val s = raw.trim()
        if (s.isEmpty() || s.any { it.isWhitespace() }) return false
        val low = s.lowercase()
        if (low.startsWith("http://") ||
            low.startsWith("https://") ||
            low.startsWith("nuvora://") ||
            low.startsWith("brows://") ||
            low.startsWith("localhost")
        ) {
            return true
        }
        return s.contains('.') && !s.endsWith('.')
    }

    fun resolveInput(input: String, engine: String = "google"): String {
        val s = input.trim()
        if (s.isEmpty()) return HOME_URL

        val low = s.lowercase()
        for (prefix in listOf("brows://", "nuvora://", "chrome://")) {
            if (low.startsWith(prefix)) {
                val page = low.removePrefix(prefix).trim('/')
                return when (page) {
                    "", "newtab" -> NEWTAB_URL
                    "settings" -> SETTINGS_URL
                    "history" -> HISTORY_URL
                    "bookmarks" -> BOOKMARKS_URL
                    "downloads" -> DOWNLOADS_URL
                    else -> "$INTERNAL_ORIGIN/$page"
                }
            }
        }

        // Reject dangerous schemes typed directly into the omnibox
        val schemeCandidate = low.substringBefore(':', "")
        if (schemeCandidate in BLOCKED_DANGEROUS_SCHEMES || schemeCandidate == "data" || schemeCandidate == "blob") {
            val encoded = URLEncoder.encode(s, "UTF-8")
            return "${searchPrefix(engine)}$encoded"
        }

        if (low == "about:blank") return "about:blank"

        if (low.startsWith("http://") || low.startsWith("https://")) {
            val parsed = parseHttpLikeUrl(s)
            return if (parsed != null) {
                s
            } else {
                "${searchPrefix(engine)}${URLEncoder.encode(s, "UTF-8")}"
            }
        }

        if (!s.any { it.isWhitespace() }) {
            val scheme = if (low.startsWith("localhost") || low.startsWith("127.")) "http" else "https"
            val candidate = "$scheme://$s"
            try {
                val u = URI(candidate)
                val host = u.host
                if (!host.isNullOrBlank() &&
                    (host.equals("localhost", ignoreCase = true) ||
                        (host.contains('.') && !host.endsWith('.')))
                ) {
                    return if (u.rawPath.isNullOrEmpty() && u.rawQuery == null && u.rawFragment == null) {
                        "$candidate/"
                    } else {
                        u.toString()
                    }
                }
            } catch (_: Exception) {
                val fallback = parseHttpLikeUrl(candidate)
                if (fallback != null &&
                    (fallback.host == "localhost" ||
                        (fallback.host.contains('.') && !fallback.host.endsWith('.')))
                ) {
                    return candidate
                }
            }
        }

        val encoded = URLEncoder.encode(s, "UTF-8")
        return "${searchPrefix(engine)}$encoded"
    }

    fun isTrackingParam(key: String): Boolean {
        val k = key.lowercase()
        return k.startsWith("utm_") || k in TRACKING_PARAMS
    }

    /**
     * Removes known tracking query parameters (`utm_*`, `fbclid`, `gclid`, etc.) while
     * preserving non-tracking query parameters and URL fragments.
     */
    fun sanitizeTrackingParams(rawUrl: String): String {
        val qMarkIdx = rawUrl.indexOf('?')
        if (qMarkIdx < 0) return rawUrl

        val schemeLow = rawUrl.substringBefore(':', "").lowercase()
        if (schemeLow != "http" && schemeLow != "https") return rawUrl

        val hashIdx = rawUrl.indexOf('#', qMarkIdx)
        val base = rawUrl.substring(0, qMarkIdx)
        val rawQuery = if (hashIdx >= 0) rawUrl.substring(qMarkIdx + 1, hashIdx) else rawUrl.substring(qMarkIdx + 1)
        val fragment = if (hashIdx >= 0) rawUrl.substring(hashIdx) else ""

        if (rawQuery.isEmpty()) return rawUrl

        val segments = rawQuery.split('&')
        val kept = ArrayList<String>(segments.size)
        var removedAny = false

        for (seg in segments) {
            if (seg.isEmpty()) {
                kept.add(seg)
                continue
            }
            val eq = seg.indexOf('=')
            val rawKey = if (eq >= 0) seg.substring(0, eq) else seg
            val decodedKey = try {
                URLDecoder.decode(rawKey, "UTF-8")
            } catch (_: Exception) {
                rawKey
            }
            if (isTrackingParam(decodedKey)) {
                removedAny = true
            } else {
                kept.add(seg)
            }
        }

        if (!removedAny) return rawUrl
        return if (kept.isEmpty() || kept.all { it.isEmpty() }) {
            "$base$fragment"
        } else {
            "$base?${kept.joinToString("&")}$fragment"
        }
    }

    fun isLocalHost(rawHost: String?): Boolean {
        if (rawHost.isNullOrBlank()) return true
        val host = rawHost.trim().trim('[', ']').lowercase()
        if (host == "localhost" || host.endsWith(".localhost") || host.endsWith(".local")) {
            return true
        }
        if (host == "::1" || host == "0:0:0:0:0:0:0:1") return true

        val ipv4Parts = host.split('.')
        if (ipv4Parts.size == 4 && ipv4Parts.all { it.toIntOrNull() in 0..255 }) {
            val b0 = ipv4Parts[0].toInt()
            val b1 = ipv4Parts[1].toInt()
            return b0 == 127 ||
                b0 == 10 ||
                (b0 == 172 && b1 in 16..31) ||
                (b0 == 192 && b1 == 168) ||
                (b0 == 169 && b1 == 254)
        }

        if (host.contains(':')) {
            return try {
                val addr = InetAddress.getByName("[$host]")
                when (addr) {
                    is Inet6Address -> addr.isLoopbackAddress || addr.isLinkLocalAddress || addr.isSiteLocalAddress
                    is Inet4Address -> addr.isLoopbackAddress || addr.isSiteLocalAddress || addr.isLinkLocalAddress
                    else -> false
                }
            } catch (_: Exception) {
                false
            }
        }
        return false
    }

    /**
     * Upgrades `http://` URLs to `https://` except for internal Nuvora origins and local/LAN hosts.
     */
    fun upgradeHttps(rawUrl: String): String {
        if (!rawUrl.startsWith("http://", ignoreCase = true)) return rawUrl
        if (isInternal(rawUrl)) return rawUrl
        val parsed = parseHttpLikeUrl(rawUrl) ?: return rawUrl
        return if (isLocalHost(parsed.host)) {
            rawUrl
        } else {
            "https://" + rawUrl.substring("http://".length)
        }
    }

    /**
     * Validates a navigation target before loading in a content WebView or launching an intent.
     */
    fun evaluateNavigation(
        rawUrl: String,
        stripTracking: Boolean,
        httpsUpgrade: Boolean,
    ): NavigationDecision {
        val trimmed = rawUrl.trim()
        if (trimmed.isEmpty()) return NavigationDecision.Blocked("Empty URL")

        val low = trimmed.lowercase()
        if (low.startsWith("nuvora://") || low.startsWith("brows://") || low.startsWith(INTERNAL_ORIGIN)) {
            val resolved = if (low.startsWith(INTERNAL_ORIGIN)) trimmed else resolveInput(trimmed)
            return NavigationDecision.OpenInternalPage(resolved)
        }

        if (low == "about:blank") {
            return NavigationDecision.LoadWebUrl("about:blank", wasModified = false)
        }

        val scheme = low.substringBefore(':', "")
        if (scheme in BLOCKED_DANGEROUS_SCHEMES || scheme == "data" || scheme == "blob") {
            return NavigationDecision.Blocked("Blocked unsafe top-level scheme: $scheme")
        }

        if (scheme == "http" || scheme == "https") {
            if (parseHttpLikeUrl(trimmed) == null) {
                return NavigationDecision.Blocked("Malformed HTTP/HTTPS URL")
            }
            var clean = trimmed
            if (stripTracking) {
                clean = sanitizeTrackingParams(clean)
            }
            if (httpsUpgrade) {
                clean = upgradeHttps(clean)
            }
            return NavigationDecision.LoadWebUrl(clean, wasModified = clean != trimmed)
        }

        if (scheme in SAFE_EXTERNAL_SCHEMES || scheme == "intent") {
            return NavigationDecision.PromptExternalApp(scheme, trimmed)
        }

        return NavigationDecision.Blocked("Unsupported URL scheme: $scheme")
    }

    fun isValidDownloadUrl(rawUrl: String?): Boolean {
        if (rawUrl.isNullOrBlank()) return false
        val trimmed = rawUrl.trim()
        if (isInternal(trimmed)) return false
        val parsed = parseHttpLikeUrl(trimmed) ?: return false
        return parsed.scheme == "http" || parsed.scheme == "https"
    }
}
