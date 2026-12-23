package com.nuvora.browser.core

import java.net.URI

/**
 * Security & routing policy for Android WebView popups and external OAuth flows.
 *
 * Key invariants:
 * - Never attempt to bypass Google's embedded WebView user-agent restriction (`disallowed_useragent`).
 * - Route OAuth endpoints that require an external user agent to Android Custom Tabs / system browser.
 * - Never allow popups to target privileged internal origins or dangerous schemes.
 * - Validate OAuth callback URLs strictly before returning into Nuvora.
 */
object AuthPopupPolicy {
    enum class PopupAction {
        DENY,
        EXTERNAL_OAUTH,
        CONTROLLED_POPUP,
        NEW_TAB,
    }

    private val GOOGLE_AUTH_HOSTS = setOf(
        "accounts.google.com",
        "oauth2.googleapis.com",
    )

    private val GOOGLE_OAUTH_PATH_PREFIXES = listOf(
        "/o/oauth2",
        "/signin/oauth",
        "/v3/signin",
        "/accountchooser",
        "/addsession",
    )

    /**
     * Returns true for OAuth endpoints known to reject embedded WebViews with `disallowed_useragent`.
     * These must be opened in Android Custom Tabs or the system browser rather than inside WebView.
     */
    fun requiresExternalBrowserForOAuth(rawUrl: String?): Boolean {
        if (rawUrl.isNullOrBlank()) return false
        val parsed = UrlPolicy.parseHttpLikeUrl(rawUrl) ?: return false
        if (parsed.scheme != "https" && parsed.scheme != "http") return false
        val host = parsed.host.lowercase()
        val path = parsed.pathAndQuery.substringBefore('?').lowercase()
        if (host in GOOGLE_AUTH_HOSTS) {
            return GOOGLE_OAUTH_PATH_PREFIXES.any { prefix -> path.startsWith(prefix) } ||
                path.contains("/oauth")
        }
        return false
    }

    /**
     * Returns true if `rawUrl` is safe to load inside a controlled popup WebView.
     * Allows `http://`, `https://`, and `about:blank` (used by `window.open('')`),
     * and rejects privileged internal origins and dangerous schemes.
     */
    fun isSafePopupUrl(rawUrl: String?): Boolean {
        if (rawUrl == null) return false
        val trimmed = rawUrl.trim()
        if (trimmed.isEmpty() || trimmed.equals("about:blank", ignoreCase = true)) {
            return true
        }
        if (UrlPolicy.isInternal(trimmed)) return false
        if (trimmed.any { it.isISOControl() || it.isWhitespace() }) return false
        val parsed = UrlPolicy.parseHttpLikeUrl(trimmed) ?: return false
        if (parsed.scheme != "http" && parsed.scheme != "https") return false
        val schemeEnd = trimmed.indexOf("://")
        if (schemeEnd >= 0) {
            val rest = trimmed.substring(schemeEnd + 3)
            val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#')
            if (authority.contains('@')) return false
        }
        return true
    }

    /**
     * Classifies an Android WebChromeClient.onCreateWindow() request.
     */
    fun classifyPopup(
        rawUrl: String?,
        isUserGesture: Boolean,
        isDialog: Boolean,
        blockedByAdblock: Boolean,
    ): PopupAction {
        if (!isUserGesture) return PopupAction.DENY
        val trimmed = rawUrl?.trim().orEmpty()
        if (trimmed.isEmpty() || trimmed.equals("about:blank", ignoreCase = true)) {
            return PopupAction.CONTROLLED_POPUP
        }
        if (!isSafePopupUrl(trimmed) || blockedByAdblock) {
            return PopupAction.DENY
        }
        if (requiresExternalBrowserForOAuth(trimmed)) {
            return PopupAction.EXTERNAL_OAUTH
        }
        return if (isDialog) PopupAction.CONTROLLED_POPUP else PopupAction.NEW_TAB
    }

    /**
     * Strictly validates an OAuth callback URL before accepting it back into the app.
     * Never accepts arbitrary schemes, userinfo, control chars, or unexpected hosts.
     */
    fun isValidOAuthCallback(
        rawUrl: String?,
        allowedSchemes: Set<String>,
        allowedHosts: Set<String> = emptySet(),
    ): Boolean {
        if (rawUrl.isNullOrBlank()) return false
        val trimmed = rawUrl.trim()
        if (trimmed != rawUrl || trimmed.any { it.isISOControl() || it.isWhitespace() } || trimmed.contains('\\')) {
            return false
        }
        val uri = try {
            URI(trimmed)
        } catch (_: Exception) {
            return false
        }
        if (!uri.isAbsolute || uri.isOpaque) return false
        val scheme = uri.scheme?.lowercase() ?: return false
        val normalizedSchemes = allowedSchemes.map { it.lowercase() }.toSet()
        if (scheme !in normalizedSchemes) return false
        if (uri.rawUserInfo != null) return false
        val authority = uri.rawAuthority
        if (authority != null && authority.contains('@')) return false

        if (allowedHosts.isNotEmpty()) {
            val host = uri.host?.lowercase() ?: return false
            val normalizedHosts = allowedHosts.map { it.lowercase() }.toSet()
            if (host !in normalizedHosts) return false
        }
        return true
    }

    /**
     * Validates an OAuth state parameter match using constant-time comparison
     * to defend against CSRF / mismatched callback injection.
     */
    fun matchesOAuthState(expectedState: String?, receivedState: String?): Boolean {
        if (expectedState.isNullOrBlank() || receivedState.isNullOrBlank()) return false
        return UrlPolicy.constantTimeEquals(expectedState, receivedState)
    }
}
