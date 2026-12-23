package com.nuvora.browser

import com.nuvora.browser.updater.AppUpdater
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdaterTest {

    @Test
    fun comparesSemverProperly() {
        assertTrue(AppUpdater.compareSemver("1.2.3", "1.2.4") < 0)
        assertEquals(0, AppUpdater.compareSemver("v1.2.3", "1.2.3"))
        assertTrue(AppUpdater.compareSemver("1.3.0", "1.2.9") > 0)
        assertTrue(AppUpdater.compareSemver("1.2.3", "2.0.0") < 0)
    }

    @Test
    fun validatesTrustedGitHubReleaseUrls() {
        assertTrue(
            AppUpdater.isTrustedReleaseUrl(
                "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Android.apk"
            )
        )
        assertFalse(
            AppUpdater.isTrustedReleaseUrl(
                "http://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Android.apk"
            )
        )
        assertFalse(
            AppUpdater.isTrustedReleaseUrl(
                "https://evil.example/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Android.apk"
            )
        )
        assertFalse(
            AppUpdater.isTrustedReleaseUrl(
                "https://user@github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Android.apk"
            )
        )
    }

    @Test
    fun picksTrustedAndroidApkAsset() {
        val release = JSONObject().put(
            "assets",
            JSONArray()
                .put(
                    JSONObject()
                        .put("name", "evil.apk")
                        .put("browser_download_url", "https://evil.example/evil.apk")
                )
                .put(
                    JSONObject()
                        .put("name", "Nuvora-Setup-x64.exe")
                        .put(
                            "browser_download_url",
                            "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
                        )
                )
                .put(
                    JSONObject()
                        .put("name", "Nuvora-v1.2.4-release.apk")
                        .put(
                            "browser_download_url",
                            "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-v1.2.4-release.apk"
                        )
                )
        )
        val picked = AppUpdater.pickAndroidApkAsset(release)
        assertEquals("Nuvora-v1.2.4-release.apk", picked?.first)
    }
}
