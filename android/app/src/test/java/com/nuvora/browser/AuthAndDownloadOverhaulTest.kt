package com.nuvora.browser

import com.nuvora.browser.core.AuthPopupPolicy
import com.nuvora.browser.downloads.DownloadController
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AuthAndDownloadOverhaulTest {

    @Test
    fun detectsGoogleOAuthRequiringExternalBrowser() {
        assertTrue(
            AuthPopupPolicy.requiresExternalBrowserForOAuth(
                "https://accounts.google.com/o/oauth2/v2/auth?client_id=abc&redirect_uri=https://app.example/cb"
            )
        )
        assertTrue(
            AuthPopupPolicy.requiresExternalBrowserForOAuth(
                "https://accounts.google.com/signin/oauth/identifier"
            )
        )
        assertTrue(
            AuthPopupPolicy.requiresExternalBrowserForOAuth(
                "https://accounts.google.com/v3/signin/identifier"
            )
        )
        assertFalse(AuthPopupPolicy.requiresExternalBrowserForOAuth("https://example.com/login"))
        assertFalse(AuthPopupPolicy.requiresExternalBrowserForOAuth("https://github.com/login/oauth/authorize"))
        assertFalse(AuthPopupPolicy.requiresExternalBrowserForOAuth("javascript:alert(1)"))
    }

    @Test
    fun validatesPopupUrlsStrictly() {
        assertTrue(AuthPopupPolicy.isSafePopupUrl(""))
        assertTrue(AuthPopupPolicy.isSafePopupUrl("about:blank"))
        assertTrue(AuthPopupPolicy.isSafePopupUrl("https://example.com/auth"))
        assertTrue(AuthPopupPolicy.isSafePopupUrl("http://localhost:3000/callback"))

        assertFalse(AuthPopupPolicy.isSafePopupUrl("javascript:alert(1)"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("file:///etc/passwd"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("data:text/html,<h1>hi</h1>"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("http://brows.internal/settings"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("https://appassets.nuvora.internal/index.html"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("https://user:pass@example.com/auth"))
        assertFalse(AuthPopupPolicy.isSafePopupUrl("https://example.com/a\nnewline"))
    }

    @Test
    fun classifiesPopupRequestsCorrectly() {
        assertEquals(
            AuthPopupPolicy.PopupAction.DENY,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "https://accounts.google.com/o/oauth2/v2/auth",
                isUserGesture = false,
                isDialog = true,
                blockedByAdblock = false,
            )
        )
        assertEquals(
            AuthPopupPolicy.PopupAction.EXTERNAL_OAUTH,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "https://accounts.google.com/o/oauth2/v2/auth?client_id=1",
                isUserGesture = true,
                isDialog = true,
                blockedByAdblock = false,
            )
        )
        assertEquals(
            AuthPopupPolicy.PopupAction.CONTROLLED_POPUP,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "about:blank",
                isUserGesture = true,
                isDialog = true,
                blockedByAdblock = false,
            )
        )
        assertEquals(
            AuthPopupPolicy.PopupAction.CONTROLLED_POPUP,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "https://example.com/sso",
                isUserGesture = true,
                isDialog = true,
                blockedByAdblock = false,
            )
        )
        assertEquals(
            AuthPopupPolicy.PopupAction.NEW_TAB,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "https://example.com/article",
                isUserGesture = true,
                isDialog = false,
                blockedByAdblock = false,
            )
        )
        assertEquals(
            AuthPopupPolicy.PopupAction.DENY,
            AuthPopupPolicy.classifyPopup(
                rawUrl = "https://ads.example/popunder",
                isUserGesture = true,
                isDialog = true,
                blockedByAdblock = true,
            )
        )
    }

    @Test
    fun validatesOAuthCallbackAndState() {
        assertTrue(
            AuthPopupPolicy.isValidOAuthCallback(
                "https://app.example.com/oauth/callback?code=123&state=xyz",
                allowedSchemes = setOf("https"),
                allowedHosts = setOf("app.example.com"),
            )
        )
        assertFalse(
            AuthPopupPolicy.isValidOAuthCallback(
                "https://evil.example.com/oauth/callback?code=123",
                allowedSchemes = setOf("https"),
                allowedHosts = setOf("app.example.com"),
            )
        )
        assertFalse(
            AuthPopupPolicy.isValidOAuthCallback(
                "javascript:alert(1)",
                allowedSchemes = setOf("https", "nuvora"),
            )
        )
        assertFalse(
            AuthPopupPolicy.isValidOAuthCallback(
                "https://user@app.example.com/oauth/callback",
                allowedSchemes = setOf("https"),
                allowedHosts = setOf("app.example.com"),
            )
        )
        assertTrue(AuthPopupPolicy.matchesOAuthState("nonce_abc_123", "nonce_abc_123"))
        assertFalse(AuthPopupPolicy.matchesOAuthState("nonce_abc_123", "nonce_abc_124"))
        assertFalse(AuthPopupPolicy.matchesOAuthState("", "nonce_abc_123"))
        assertFalse(AuthPopupPolicy.matchesOAuthState(null, null))
    }

    @Test
    fun resolvesDownloadMimeTypesAndInstallables() {
        assertEquals(
            "application/pdf",
            DownloadController.resolveMimeType("application/octet-stream", "application/pdf", "doc.bin")
        )
        assertEquals(
            "image/png",
            DownloadController.resolveMimeType("image/png; charset=binary", null, "photo.unknown")
        )
        assertEquals(
            "application/zip",
            DownloadController.resolveMimeType("", "", "archive.zip")
        )
        assertEquals(
            "application/octet-stream",
            DownloadController.resolveMimeType("", "application/octet-stream", "noext")
        )
        assertEquals("application/vnd.android.package-archive", DownloadController.guessMimeFromFileName("app.APK"))
        assertNull(DownloadController.guessMimeFromFileName("README"))

        assertTrue(DownloadController.isInstallableOrExecutable("update.apk", "application/octet-stream"))
        assertTrue(DownloadController.isInstallableOrExecutable("file.bin", "application/vnd.android.package-archive"))
        assertFalse(DownloadController.isInstallableOrExecutable("report.pdf", "application/pdf"))
    }

    @Test
    fun sanitizesDownloadFilenames() {
        assertEquals("report.pdf", DownloadController.sanitizeFileName("../../report.pdf"))
        assertEquals("bad_name_.txt", DownloadController.sanitizeFileName("bad:name?.txt"))
        assertTrue(DownloadController.sanitizeFileName("...").endsWith(".bin"))
    }
}
