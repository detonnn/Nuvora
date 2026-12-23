package com.nuvora.browser.updater

import com.nuvora.browser.downloads.DownloadController
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL

/**
 * In-app updater for Nuvora Android.
 *
 * Security invariants:
 * - Checks only the official HTTPS GitHub Releases API for `detonnn/Nuvora`.
 * - Downloads APK assets strictly from `https://github.com/detonnn/Nuvora/releases/download/`.
 * - Uses Android's DownloadManager + explicit system Package Installer confirmation (in-place upgrade).
 */
object AppUpdater {
    const val RELEASES_LATEST_API = "https://api.github.com/repos/detonnn/Nuvora/releases/latest"
    const val TRUSTED_DOWNLOAD_PREFIX = "https://github.com/detonnn/Nuvora/releases/download/"

    private fun parseSemver(raw: String): Triple<Int, Int, Int> {
        val core = raw.trim().removePrefix("v").removePrefix("V").substringBefore('-').substringBefore('+')
        val parts = core.split('.').map { it.toIntOrNull() ?: 0 }
        return Triple(parts.getOrElse(0) { 0 }, parts.getOrElse(1) { 0 }, parts.getOrElse(2) { 0 })
    }

    fun compareSemver(current: String, latest: String): Int {
        val c = parseSemver(current)
        val l = parseSemver(latest)
        return compareValuesBy(c, l, { it.first }, { it.second }, { it.third })
    }

    fun isTrustedReleaseUrl(raw: String?): Boolean {
        if (raw.isNullOrBlank() || raw != raw.trim()) return false
        if (!raw.startsWith(TRUSTED_DOWNLOAD_PREFIX)) return false
        if (raw.any { it.isWhitespace() || it.isISOControl() }) return false
        val uri = try {
            URI(raw)
        } catch (_: Exception) {
            return false
        }
        return uri.scheme.equals("https", ignoreCase = true) &&
            uri.host.equals("github.com", ignoreCase = true) &&
            uri.rawUserInfo == null &&
            uri.rawPath?.startsWith("/detonnn/Nuvora/releases/download/") == true
    }

    fun pickAndroidApkAsset(release: JSONObject): Pair<String, String>? {
        val assets = release.optJSONArray("assets") ?: return null
        var fallback: Pair<String, String>? = null
        for (i in 0 until assets.length()) {
            val asset = assets.optJSONObject(i) ?: continue
            val name = asset.optString("name", "").trim()
            val url = asset.optString("browser_download_url", "").trim()
            if (!isTrustedReleaseUrl(url)) continue
            val lower = name.lowercase()
            if (!lower.endsWith(".apk")) continue
            if (lower.contains("release") || lower.contains("nuvora")) {
                return name to url
            }
            if (fallback == null) {
                fallback = name to url
            }
        }
        return fallback
    }

    fun checkLatestRelease(currentVersion: String): JSONObject {
        val out = JSONObject().put("current_version", currentVersion)
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(RELEASES_LATEST_API).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 8_000
                readTimeout = 8_000
                setRequestProperty("Accept", "application/vnd.github+json")
                setRequestProperty("User-Agent", "Nuvora-Android/$currentVersion")
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                return out
                    .put("ok", false)
                    .put("available", false)
                    .put("error", "Update server returned HTTP $code.")
            }
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val json = JSONObject(body)
            val tag = json.optString("tag_name", "").trim()
            val latest = tag.removePrefix("v").removePrefix("V")
            val releaseUrl = json.optString("html_url", "").trim()
            val picked = pickAndroidApkAsset(json)
            val available = latest.isNotEmpty() && compareSemver(currentVersion, latest) < 0 && picked != null
            out
                .put("ok", true)
                .put("available", available)
                .put("latest_version", latest)
                .put("tag", tag)
                .put("release_url", releaseUrl)
                .apply {
                    if (picked != null) {
                        put("asset_name", picked.first)
                        put("asset_url", picked.second)
                    }
                }
        } catch (e: Exception) {
            out
                .put("ok", false)
                .put("available", false)
                .put("error", e.message ?: "Could not reach update server.")
        } finally {
            conn?.disconnect()
        }
    }

    fun downloadUpdateApk(
        downloadController: DownloadController,
        url: String,
    ): Result<Unit> {
        if (!isTrustedReleaseUrl(url)) {
            return Result.failure(SecurityException("Refusing to download update from an untrusted URL."))
        }
        return downloadController.enqueueDownload(
            rawUrl = url,
            mimeType = "application/vnd.android.package-archive",
        ).map { }
    }
}
