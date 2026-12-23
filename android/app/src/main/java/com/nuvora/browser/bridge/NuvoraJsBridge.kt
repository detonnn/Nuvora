package com.nuvora.browser.bridge

import android.os.Handler
import android.os.Looper
import android.webkit.JavascriptInterface
import android.webkit.WebView
import com.nuvora.browser.BuildConfig
import com.nuvora.browser.core.SuggestionEngine
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.downloads.DownloadController
import com.nuvora.browser.engine.BrowserEngineController
import com.nuvora.browser.model.AppSettings
import com.nuvora.browser.pulse.PulseController
import com.nuvora.browser.storage.NuvoraDatabase
import com.nuvora.browser.updater.AppUpdater
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * Controlled, token-authenticated React <-> Kotlin bridge.
 *
 * Security invariants:
 * 1. Attached EXCLUSIVELY to the local trusted `uiWebView` (never to content WebViews).
 * 2. Validates the per-process cryptographic `sessionToken` on every call.
 * 3. Validates on the Android Main Thread that `uiWebView.url` belongs strictly to
 *    `https://appassets.nuvora.internal/`.
 * 4. Validates action names and structured JSON payloads before executing any operation,
 *    resolving asynchronously back to React via `window.__nuvoraResolve(...)`.
 */
class NuvoraJsBridge(
    private val uiWebViewProvider: () -> WebView?,
    private val sessionToken: String,
    private val engine: BrowserEngineController,
    private val database: NuvoraDatabase,
    private val suggestionEngine: SuggestionEngine,
    private val downloadController: DownloadController,
    private val pulseController: PulseController,
    private val onOverlayExpandedChanged: (Boolean, Boolean) -> Unit,
    private val onRequestDefaultBrowserRole: () -> Boolean,
    private val onShareUrl: (String, String) -> Unit,
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val updateExecutor = Executors.newSingleThreadExecutor { r ->
        Thread(r, "nuvora-updater").apply { isDaemon = true }
    }

    @JavascriptInterface
    fun postMessage(rawJson: String) {
        val parsed = try {
            JSONObject(rawJson)
        } catch (_: Exception) {
            return
        }

        val requestId = parsed.optString("requestId", "").take(64)
        val incomingToken = parsed.optString("token", "")
        val action = parsed.optString("action", "").trim()
        val payload = parsed.optJSONObject("payload") ?: JSONObject()

        if (action.isEmpty() || !UrlPolicy.constantTimeEquals(incomingToken, sessionToken)) {
            if (requestId.isNotEmpty()) {
                sendResponse(requestId, ok = false, data = null, error = "Unauthorized bridge message")
            }
            return
        }

        mainHandler.post {
            val uiWv = uiWebViewProvider() ?: return@post
            if (!UrlPolicy.isTrustedUiUrl(uiWv.url)) {
                sendResponse(requestId, ok = false, data = null, error = "Untrusted UI origin")
                return@post
            }

            try {
                if (action == "checkForUpdates") {
                    updateExecutor.execute {
                        val res = AppUpdater.checkLatestRelease(BuildConfig.VERSION_NAME)
                        mainHandler.post {
                            if (requestId.isNotEmpty()) {
                                sendResponse(requestId, ok = true, data = res, error = null)
                            }
                        }
                    }
                    return@post
                }
                val resultData = handleValidatedAction(action, payload)
                if (requestId.isNotEmpty()) {
                    sendResponse(requestId, ok = true, data = resultData, error = null)
                }
            } catch (e: Exception) {
                if (requestId.isNotEmpty()) {
                    sendResponse(
                        requestId = requestId,
                        ok = false,
                        data = null,
                        error = e.message ?: "Bridge operation failed"
                    )
                }
            }
        }
    }

    private fun handleValidatedAction(action: String, payload: JSONObject): Any {
        return when (action) {
            "ready", "getTabState" -> {
                val snap = engine.buildStateSnapshot()
                engine.emitState()
                snap.toJson()
            }

            "setOverlayExpanded" -> {
                val expanded = payload.optBoolean("expanded", false)
                val focusInput = payload.optBoolean("focusInput", false)
                onOverlayExpandedChanged(expanded, focusInput)
                JSONObject().put("expanded", expanded)
            }

            "createTab" -> {
                val url = payload.optString("url", UrlPolicy.HOME_URL).ifBlank { UrlPolicy.HOME_URL }
                val isPrivate = payload.optBoolean("private", false)
                val tabId = engine.createTab(url, isPrivate = isPrivate, select = true)
                JSONObject().put("tabId", tabId)
            }

            "closeTab" -> {
                val id = payload.optInt("id", -1)
                require(id >= 0) { "Missing valid tab id" }
                JSONObject().put("closed", engine.closeTab(id))
            }

            "closeAllTabs" -> {
                val privateOnly = payload.optBoolean("privateOnly", false)
                engine.closeAllTabs(privateOnly)
                JSONObject().put("ok", true)
            }

            "switchTab" -> {
                val id = payload.optInt("id", -1)
                require(id >= 0) { "Missing valid tab id" }
                JSONObject().put("switched", engine.switchTab(id))
            }

            "navigate" -> {
                val input = payload.optString("input", "").trim()
                require(input.isNotEmpty()) { "Navigation input cannot be empty" }
                val tabId = if (payload.has("tabId")) payload.optInt("tabId") else null
                engine.navigate(input, tabId)
                JSONObject().put("ok", true)
            }

            "goBack" -> JSONObject().put("handled", engine.goBack())
            "goForward" -> JSONObject().put("handled", engine.goForward())
            "reload" -> {
                engine.reload()
                JSONObject().put("ok", true)
            }
            "stopLoading" -> {
                engine.stopLoading()
                JSONObject().put("ok", true)
            }
            "goHome" -> {
                engine.goHome()
                JSONObject().put("ok", true)
            }

            "setPrivateMode" -> {
                val priv = payload.optBoolean("private", true)
                val tabId = engine.setPrivateMode(priv)
                JSONObject().put("tabId", tabId).put("private", priv)
            }

            "openSettings" -> {
                val section = payload.optString("section", "started").trim()
                val route = when (section) {
                    "history" -> UrlPolicy.HISTORY_URL
                    "bookmarks" -> UrlPolicy.BOOKMARKS_URL
                    "downloads" -> UrlPolicy.DOWNLOADS_URL
                    else -> UrlPolicy.SETTINGS_URL
                }
                engine.navigate(route)
                JSONObject().put("route", route)
            }

            "getSuggestions" -> {
                val query = payload.optString("query", "")
                val cfg = engine.currentSettings()
                val isPriv = engine.activeTab()?.isPrivate ?: false
                val items = suggestionEngine.buildSuggestions(
                    rawQuery = query,
                    settings = cfg,
                    bookmarksSearch = database::searchBookmarks,
                    historySearchDistinct = database::searchHistoryDistinct,
                )
                suggestionEngine.triggerLiveFetchIfNeeded(
                    rawQuery = query,
                    engine = cfg.searchEngine,
                    isPrivateMode = isPriv,
                    autocompleteEnabled = cfg.autocomplete,
                ) { readyQuery ->
                    pushLiveSuggestionsUpdate(readyQuery)
                }
                JSONArray().apply { items.forEach { put(it.toJson()) } }
            }

            "getBookmarks" -> {
                val list = database.listBookmarks()
                JSONArray().apply { list.forEach { put(it.toJson()) } }
            }

            "addBookmark" -> {
                val rawUrl = payload.optString("url", "").trim()
                val title = payload.optString("title", "").trim()
                require(rawUrl.isNotEmpty()) { "Bookmark URL is required" }
                val normalized = if (rawUrl.startsWith("http://", ignoreCase = true) ||
                    rawUrl.startsWith("https://", ignoreCase = true)
                ) {
                    rawUrl
                } else {
                    "https://$rawUrl"
                }
                val item = database.addOrUpdateBookmarkByUrl(normalized, title.ifEmpty { normalized })
                engine.invalidateBookmarksCache()
                engine.emitState()
                item?.toJson() ?: JSONObject().put("ok", true)
            }

            "updateBookmark" -> {
                val id = payload.optLong("id", -1L)
                val title = payload.optString("title", "").trim()
                val rawUrl = payload.optString("url", "").trim()
                require(id >= 0L && rawUrl.isNotEmpty()) { "Valid bookmark id and URL are required" }
                val normalized = if (rawUrl.startsWith("http://", ignoreCase = true) ||
                    rawUrl.startsWith("https://", ignoreCase = true)
                ) {
                    rawUrl
                } else {
                    "https://$rawUrl"
                }
                val updated = database.updateBookmark(id, title, normalized)
                engine.invalidateBookmarksCache()
                engine.emitState()
                JSONObject().put("updated", updated)
            }

            "removeBookmark" -> {
                val id = payload.optLong("id", -1L)
                require(id >= 0L) { "Valid bookmark id is required" }
                val deleted = database.deleteBookmark(id)
                engine.invalidateBookmarksCache()
                engine.emitState()
                JSONObject().put("deleted", deleted)
            }

            "toggleBookmark" -> {
                val active = engine.activeTab()
                val url = payload.optString("url", active?.url.orEmpty()).trim()
                val title = payload.optString("title", active?.title.orEmpty()).trim()
                if (url.isEmpty() || UrlPolicy.isInternal(url)) {
                    JSONObject().put("bookmarked", false)
                } else {
                    val nowBookmarked = database.toggleBookmark(url, title)
                    engine.invalidateBookmarksCache()
                    engine.emitState()
                    JSONObject().put("bookmarked", nowBookmarked)
                }
            }

            "importBookmarksHtml" -> {
                val html = payload.optString("html", "")
                val count = database.importNetscapeHtml(html)
                engine.invalidateBookmarksCache()
                engine.emitState()
                JSONObject()
                    .put("ok", true)
                    .put("source_name", "Bookmarks HTML File")
                    .put("bookmarks_imported", count)
                    .put("history_imported", 0)
            }

            "getHistory", "searchHistory" -> {
                val query = payload.optString("query", "").trim()
                val limit = payload.optInt("limit", 200).coerceIn(1, 500)
                val list = if (query.isEmpty()) {
                    database.listHistory(limit)
                } else {
                    database.searchHistory(query, limit)
                }
                JSONArray().apply { list.forEach { put(it.toJson()) } }
            }

            "removeHistoryItem" -> {
                val id = payload.optLong("id", -1L)
                require(id >= 0L) { "Valid history id is required" }
                JSONObject().put("deleted", database.deleteHistory(id))
            }

            "clearHistory" -> {
                database.clearHistory()
                JSONObject().put("ok", true)
            }

            "clearBrowsingData" -> {
                val hist = payload.optBoolean("history", true)
                val cookies = payload.optBoolean("cookies", true)
                val cache = payload.optBoolean("cache", true)
                engine.clearBrowsingData(
                    clearHistory = hist,
                    clearCookiesAndSiteData = cookies,
                    clearCache = cache,
                )
                JSONObject().put("ok", true)
            }

            "getSettings" -> engine.currentSettings().toJson()

            "updateSettings" -> {
                val next = AppSettings.fromJson(payload, fallback = engine.currentSettings())
                engine.updateSettings(next).toJson()
            }

            "completeOnboarding" -> {
                val cur = engine.currentSettings()
                val updated = engine.updateSettings(cur.copy(onboardingCompleted = true))
                updated.toJson()
            }

            "requestDefaultBrowser" -> {
                val launched = onRequestDefaultBrowserRole()
                JSONObject().put("ok", launched)
            }

            "requestDownload" -> {
                val url = payload.optString("url", "").trim()
                val res = downloadController.enqueueDownload(rawUrl = url)
                val rec = res.getOrThrow()
                rec.toJson()
            }

            "getDownloads" -> {
                val list = downloadController.listDownloadsWithLiveStatus()
                JSONArray().apply { list.forEach { put(it.toJson()) } }
            }

            "getDownloadIcon" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                val dataUrl = downloadController.getDownloadIconDataUrl(id)
                JSONObject().put("dataUrl", dataUrl ?: JSONObject.NULL)
            }

            "openDownloadFile" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                val res = downloadController.openDownload(id)
                if (res.isSuccess) {
                    JSONObject().put("ok", true)
                } else {
                    JSONObject()
                        .put("ok", false)
                        .put("error", res.exceptionOrNull()?.message ?: "Could not open file.")
                }
            }

            "openDownloadWith" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                val res = downloadController.openDownloadWith(id)
                if (res.isSuccess) {
                    JSONObject().put("ok", true)
                } else {
                    JSONObject()
                        .put("ok", false)
                        .put("error", res.exceptionOrNull()?.message ?: "Could not open file.")
                }
            }

            "shareDownload" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                val res = downloadController.shareDownload(id)
                if (res.isSuccess) {
                    JSONObject().put("ok", true)
                } else {
                    JSONObject()
                        .put("ok", false)
                        .put("error", res.exceptionOrNull()?.message ?: "Could not share file.")
                }
            }

            "removeDownload" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                JSONObject().put("ok", downloadController.removeDownloadFromHistory(id))
            }

            "retryDownload" -> {
                val id = payload.optLong("id", -1L)
                require(id > 0L) { "Valid download id is required" }
                val res = downloadController.retryDownload(id)
                if (res.isSuccess) {
                    JSONObject().put("ok", true)
                } else {
                    JSONObject()
                        .put("ok", false)
                        .put("error", res.exceptionOrNull()?.message ?: "Could not retry download.")
                }
            }

            "clearDownloads" -> {
                downloadController.clearDownloadHistory()
                JSONObject().put("ok", true)
            }

            "shareCurrentPage" -> {
                val cur = engine.activeTab()
                val url = payload.optString("url", cur?.url.orEmpty())
                val title = payload.optString("title", cur?.title.orEmpty())
                if (!UrlPolicy.isInternal(url)) {
                    onShareUrl(url, title)
                }
                JSONObject().put("ok", true)
            }

            "getBrowserVersion" -> {
                JSONObject()
                    .put("product", "Nuvora")
                    .put("tagline", "Explore Beyond.")
                    .put("platform", "android")
                    .put("versionName", BuildConfig.VERSION_NAME)
                    .put("versionCode", BuildConfig.VERSION_CODE)
                    .put("productionSigned", BuildConfig.PRODUCTION_SIGNED)
                    .put("webViewPackage", WebView.getCurrentWebViewPackage()?.versionName ?: "System WebView")
            }

            "installUpdate" -> {
                val url = payload.optString("url", "").trim()
                val res = AppUpdater.downloadUpdateApk(downloadController, url)
                if (res.isSuccess) {
                    JSONObject().put("ok", true)
                } else {
                    JSONObject()
                        .put("ok", false)
                        .put("error", res.exceptionOrNull()?.message ?: "Could not start update download.")
                }
            }

            "getPulseSettings" -> pulseController.stateJson()

            "updatePulseSettings" -> pulseController.updateSettings(payload)

            "testPulseNotification" -> pulseController.sendTestNotification()

            "openPulseNotificationSettings" -> pulseController.openSystemNotificationSettings()

            else -> throw IllegalArgumentException("Unknown Nuvora bridge action: $action")
        }
    }

    private fun pushLiveSuggestionsUpdate(query: String) {
        mainHandler.post {
            val uiWv = uiWebViewProvider() ?: return@post
            val cfg = engine.currentSettings()
            val items = suggestionEngine.buildSuggestions(
                rawQuery = query,
                settings = cfg,
                bookmarksSearch = database::searchBookmarks,
                historySearchDistinct = database::searchHistoryDistinct,
            )
            val payload = JSONObject().apply {
                put("query", query)
                put("items", JSONArray().apply { items.forEach { put(it.toJson()) } })
            }
            uiWv.evaluateJavascript(
                "window.__nuvoraLiveSuggestions&&window.__nuvoraLiveSuggestions($payload);",
                null
            )
        }
    }

    private fun sendResponse(
        requestId: String,
        ok: Boolean,
        data: Any?,
        error: String?,
    ) {
        if (requestId.isEmpty()) return
        val envelope = JSONObject().apply {
            put("requestId", requestId)
            put("ok", ok)
            if (data != null) put("data", data)
            if (!error.isNullOrEmpty()) put("error", error)
        }
        mainHandler.post {
            val uiWv = uiWebViewProvider() ?: return@post
            uiWv.evaluateJavascript(
                "window.__nuvoraResolve&&window.__nuvoraResolve($envelope);",
                null
            )
        }
    }
}
