package com.nuvora.browser

import com.nuvora.browser.core.UrlPolicy
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UrlPolicySecurityTest {

    @Test
    fun acceptsExactTrustedUiOriginOnly() {
        assertTrue(UrlPolicy.isTrustedUiUrl("${UrlPolicy.TRUSTED_UI_ORIGIN}/index.html?platform=android&surface=mobile"))
        assertTrue(UrlPolicy.isTrustedUiUrl("${UrlPolicy.TRUSTED_UI_ORIGIN}/"))
        assertTrue(UrlPolicy.isTrustedUiUrl("https://appassets.nuvora.internal:443/index.html"))
        assertTrue(UrlPolicy.isTrustedUiUrl("HTTPS://APPASSETS.NUVORA.INTERNAL/index.html"))
    }

    @Test
    fun rejectsLookalikeHostsSchemesAndPorts() {
        val rejected = listOf(
            "http://appassets.nuvora.internal/index.html",
            "https://appassets.nuvora.internal.evil.example/index.html",
            "https://evil-appassets.nuvora.internal/index.html",
            "https://appassets.nuvora.internal./index.html",
            "https://appassets.nuvora.internal:8443/index.html",
            "https://appassets.nuvora.internal:444/index.html",
            "https://appassets.nuvora.internal:/index.html",
            "https://appassets.nuvora.internal%2eevil.example/index.html",
            "https://appassets.nuvora.internal.evil.example@attacker.example/",
        )
        for (url in rejected) {
            assertFalse("must reject $url", UrlPolicy.isTrustedUiUrl(url))
        }
    }

    @Test
    fun rejectsUserInfoMalformedAndNonHttpUrls() {
        val rejected = listOf(
            "https://user@appassets.nuvora.internal/index.html",
            "https://user:pass@appassets.nuvora.internal/index.html",
            "https://@appassets.nuvora.internal/index.html",
            "https://appassets.nuvora.internal@evil.example/",
            "https://appassets.nuvora.internal\\@evil.example/",
            "https://appassets.nuvora.internal/index.html extra",
            " https://appassets.nuvora.internal/index.html",
            "https://appassets.nuvora.internal/%zz",
            "//appassets.nuvora.internal/index.html",
            "javascript:alert(1)",
            "file:///data/data/com.nuvora.browser/files/index.html",
            "http://brows.internal/newtab",
            "",
            "   ",
            null,
        )
        for (url in rejected) {
            assertFalse("must reject $url", UrlPolicy.isTrustedUiUrl(url))
        }
    }

    @Test
    fun constantTimeTokenComparisonMatchesOnlyEqualTokens() {
        assertTrue(UrlPolicy.constantTimeEquals("session-token-123", "session-token-123"))
        assertFalse(UrlPolicy.constantTimeEquals("session-token-123", "session-token-124"))
        assertFalse(UrlPolicy.constantTimeEquals("session-token-123", "session-token-12"))
        assertFalse(UrlPolicy.constantTimeEquals("", "session-token-123"))
        assertFalse(UrlPolicy.constantTimeEquals(null, "session-token-123"))
        assertFalse(UrlPolicy.constantTimeEquals("session-token-123", null))
    }
}
