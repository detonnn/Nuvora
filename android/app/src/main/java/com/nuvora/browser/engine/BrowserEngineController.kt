package com.nuvora.browser.engine

import android.annotation.SuppressLint
import android.app.Dialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.net.http.SslError
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.Parcel
import android.os.SystemClock
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import com.nuvora.browser.BuildConfig
import com.nuvora.browser.core.AdblockEngine
import com.nuvora.browser.core.AuthPopupPolicy
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.downloads.DownloadController
import com.nuvora.browser.model.AppSettings
import com.nuvora.browser.model.BookmarkItem
import com.nuvora.browser.model.BrowserStateSnapshot
import com.nuvora.browser.model.TabSnapshot
import com.nuvora.browser.storage.NuvoraDatabase
import java.io.ByteArrayInputStream
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Native Android System WebView Multi-Tab Browser Engine.
 *
 * Security, Stability & Memory Guarantees:
 * - Never attaches JavaScript bridge interfaces (`@JavascriptInterface`) to content WebViews.
 * - Never ignores or bypasses SSL certificate errors (`handler.cancel()` enforced).
 * - Validates all external intents (`mailto:`, `tel:`, `intent://`, etc.) and asks user confirmation.
 * - Caps concurrent live background WebViews (`MAX_LIVE_WEBVIEWS = 5`) using LRU hibernation
 *   (`saveState` -> `destroy`), responds to OS `onTrimMemory`, and handles `onRenderProcessGone`
 *   gracefully so low-memory renderer kills never crash the browser app.
 * - Bounds `onSaveInstanceState` bundle size to prevent `TransactionTooLargeException`.
 */
class BrowserEngineController(
    private val activityContext: Context,
    private val contentContainer: FrameLayout,
    private val fullscreenContainer: FrameLayout,
    private val database: NuvoraDatabase,
    @Volatile private var adblockEngine: AdblockEngine,
    private val downloadController: DownloadController,
    private val onStateChanged: (BrowserStateSnapshot) -> Unit,
    private val onFullscreenChanged: (Boolean) -> Unit,
    private val onToast: (String) -> Unit,
    private val onOpenInternalRoute: (String) -> Unit,
) {
    class TabEntry(
        val id: Int,
        @Volatile var url: String,
        var title: String = "New Tab",
        val isPrivate: Boolean = false,
        var isLoading: Boolean = false,
        var progress: Int = 0,
        var canGoBack: Boolean = false,
        var canGoForward: Boolean = false,
        var lastActiveTick: Long = 0L,
        var webView: WebView? = null,
        var savedWebViewBundle: Bundle? = null,
    ) {
        fun toSnapshot(): TabSnapshot = TabSnapshot(
            id = id,
            title = title,
            url = url,
            isPrivate = isPrivate,
            isLoading = isLoading,
            progress = progress,
            canGoBack = canGoBack,
            canGoForward = canGoForward,
        )
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val tabs = ArrayList<TabEntry>()
    private var activeTabId: Int? = null
    private var nextTabId: Int = 1
    private var accessClock: Long = 1L

    @Volatile private var settings: AppSettings = database.loadSettings()
    private val pendingBlockedCount = AtomicLong(0L)
    private val flushScheduled = AtomicBoolean(false)

    private var lastPersistedSessionKey: String? = null
    private var bookmarksCache: List<BookmarkItem>? = null
    private var stateEmitScheduled: Boolean = false
    private var lastProgressEmitValue: Int = -1
    private var lastProgressEmitAt: Long = 0L
    private val cosmeticInjectedUrl = HashMap<String, String>()
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "nuvora-web-io").apply { isDaemon = true }
    }

    // HTML5 Fullscreen custom view state
    private var customFullscreenView: View? = null
    private var customFullscreenCallback: WebChromeClient.CustomViewCallback? = null

    // Controlled popup WebView state (at most one active popup dialog at a time)
    private var activePopupDialog: Dialog? = null
    private var activePopupWebView: WebView? = null
    private var activePopupTitleView: TextView? = null

    init {
        applyCookiePolicy(settings)
    }

    fun currentSettings(): AppSettings = settings

    fun replaceAdblockEngine(newEngine: AdblockEngine) {
        adblockEngine = newEngine
        tabs.forEach { tab ->
            if (!UrlPolicy.isInternal(tab.url)) {
                tab.webView?.let { injectCosmeticShield(it, tab.url, force = true) }
            }
        }
    }

    fun invalidateBookmarksCache() {
        bookmarksCache = null
    }

    fun isHtmlFullscreenActive(): Boolean = customFullscreenView != null

    fun exitHtmlFullscreen(): Boolean {
        if (customFullscreenView == null) return false
        val cb = customFullscreenCallback
        cleanupFullscreenView()
        try {
            cb?.onCustomViewHidden()
        } catch (_: Exception) {
        }
        return true
    }

    fun focusActiveWebView() {
        val tab = activeTab() ?: return
        if (!UrlPolicy.isInternal(tab.url)) {
            tab.webView?.requestFocus()
        }
    }

    fun initializeTabs(savedInstanceState: Bundle?, initialExternalUrl: String?) {
        tabs.clear()
        val restored = savedInstanceState?.let { restoreFromInstanceState(it) } ?: false

        if (!restored) {
            val persisted = database.loadSession()
            when {
                !initialExternalUrl.isNullOrBlank() -> {
                    createTab(initialExternalUrl, isPrivate = false, select = true)
                }
                settings.startupMode == "continue" && persisted.urls.isNotEmpty() -> {
                    val safeIdx = persisted.activeIndex.coerceIn(0, persisted.urls.lastIndex)
                    persisted.urls.forEachIndexed { index, savedUrl ->
                        createTab(
                            initialInput = savedUrl,
                            isPrivate = false,
                            select = index == safeIdx,
                            lazyIfBackground = index != safeIdx,
                        )
                    }
                }
                settings.startupMode == "custom" && settings.startupUrls.isNotBlank() -> {
                    val customList = settings.startupUrls
                        .split(',', '\n')
                        .map { it.trim() }
                        .filter { it.isNotEmpty() }
                    if (customList.isEmpty()) {
                        createTab(UrlPolicy.HOME_URL, isPrivate = false, select = true)
                    } else {
                        customList.forEachIndexed { idx, raw ->
                            createTab(raw, isPrivate = false, select = idx == 0, lazyIfBackground = idx != 0)
                        }
                    }
                }
                else -> {
                    createTab(UrlPolicy.HOME_URL, isPrivate = false, select = true)
                }
            }
        } else if (!initialExternalUrl.isNullOrBlank()) {
            createTab(initialExternalUrl, isPrivate = false, select = true)
        }

        emitState()
    }

    fun activeTab(): TabEntry? = tabs.firstOrNull { it.id == activeTabId } ?: tabs.firstOrNull()

    fun isActiveTabShowingExternalWebPage(): Boolean {
        val tab = activeTab() ?: return false
        return !UrlPolicy.isInternal(tab.url)
    }

    fun createTab(
        initialInput: String = UrlPolicy.HOME_URL,
        isPrivate: Boolean = false,
        select: Boolean = true,
        lazyIfBackground: Boolean = false,
    ): Int {
        val id = nextTabId++
        val resolved = UrlPolicy.resolveInput(initialInput, settings.searchEngine)
        val entry = TabEntry(
            id = id,
            url = resolved,
            title = defaultTitleForUrl(resolved),
            isPrivate = isPrivate,
            lastActiveTick = ++accessClock,
        )
        tabs.add(entry)

        if (select || activeTabId == null) {
            exitHtmlFullscreen()
            activeTab()?.webView?.onPause()
            activeTabId = id
            attachActiveTabWebViewIfNeeded(entry, navigateInitial = true)
        } else if (!lazyIfBackground && !UrlPolicy.isInternal(resolved)) {
            ensureWebViewForTab(entry)
            loadUrlIntoTab(entry, resolved)
            entry.webView?.onPause()
        }

        evictExcessBackgroundWebViews(MAX_LIVE_WEBVIEWS)
        persistSession()
        emitState()
        return id
    }

    fun switchTab(tabId: Int): Boolean {
        val target = tabs.firstOrNull { it.id == tabId } ?: return false
        target.lastActiveTick = ++accessClock
        if (activeTabId == tabId) {
            emitState()
            return true
        }
        exitHtmlFullscreen()
        dismissActivePopup()
        activeTab()?.webView?.onPause()
        activeTabId = tabId
        attachActiveTabWebViewIfNeeded(target, navigateInitial = target.webView == null)
        target.webView?.onResume()
        evictExcessBackgroundWebViews(MAX_LIVE_WEBVIEWS)
        persistSession()
        emitState()
        return true
    }

    fun closeTab(tabId: Int): Boolean {
        val idx = tabs.indexOfFirst { it.id == tabId }
        if (idx < 0) return false

        if (activeTabId == tabId) {
            exitHtmlFullscreen()
            dismissActivePopup()
        }

        val removed = tabs.removeAt(idx)
        val wasPrivate = removed.isPrivate
        destroyTabWebView(removed)

        if (wasPrivate && tabs.none { it.isPrivate }) {
            purgePrivateSessionData()
        }

        if (tabs.isEmpty()) {
            createTab(UrlPolicy.HOME_URL, isPrivate = false, select = true)
            return true
        }

        if (activeTabId == tabId) {
            val nextIdx = (idx - 1).coerceAtLeast(0).coerceAtMost(tabs.lastIndex)
            val nextTab = tabs[nextIdx]
            nextTab.lastActiveTick = ++accessClock
            activeTabId = nextTab.id
            attachActiveTabWebViewIfNeeded(nextTab, navigateInitial = nextTab.webView == null)
            nextTab.webView?.onResume()
        }

        persistSession()
        emitState()
        return true
    }

    fun closeAllTabs(privateOnly: Boolean = false) {
        exitHtmlFullscreen()
        val toRemove = if (privateOnly) tabs.filter { it.isPrivate } else tabs.toList()
        toRemove.forEach { tab ->
            tabs.remove(tab)
            destroyTabWebView(tab)
        }
        if (toRemove.any { it.isPrivate } && tabs.none { it.isPrivate }) {
            purgePrivateSessionData()
        }
        if (tabs.isEmpty()) {
            createTab(UrlPolicy.HOME_URL, isPrivate = false, select = true)
        } else {
            val fallback = activeTab() ?: tabs.last()
            fallback.lastActiveTick = ++accessClock
            activeTabId = fallback.id
            attachActiveTabWebViewIfNeeded(fallback, navigateInitial = fallback.webView == null)
            fallback.webView?.onResume()
            persistSession()
            emitState()
        }
    }

    fun setPrivateMode(enablePrivate: Boolean): Int {
        val cur = activeTab()
        if (cur != null && cur.isPrivate == enablePrivate) {
            emitState()
            return cur.id
        }
        val existing = tabs.lastOrNull { it.isPrivate == enablePrivate }
        return if (existing != null) {
            switchTab(existing.id)
            existing.id
        } else {
            createTab(UrlPolicy.HOME_URL, isPrivate = enablePrivate, select = true)
        }
    }

    fun navigate(rawInput: String, targetTabId: Int? = null) {
        val tab = (targetTabId?.let { id -> tabs.firstOrNull { it.id == id } } ?: activeTab())
            ?: run {
                createTab(rawInput, isPrivate = false, select = true)
                return
            }

        tab.lastActiveTick = ++accessClock
        val resolved = UrlPolicy.resolveInput(rawInput, settings.searchEngine)
        loadUrlIntoTab(tab, resolved)
        evictExcessBackgroundWebViews(MAX_LIVE_WEBVIEWS)
        persistSession()
        emitState()
    }

    fun goHome() {
        navigate(UrlPolicy.HOME_URL)
    }

    fun canActiveTabGoBack(): Boolean {
        val tab = activeTab() ?: return false
        val wv = tab.webView
        return if (!UrlPolicy.isInternal(tab.url) && wv != null && wv.canGoBack()) {
            true
        } else {
            tab.canGoBack
        }
    }

    fun goBack(): Boolean {
        if (exitHtmlFullscreen()) return true
        val tab = activeTab() ?: return false
        val wv = tab.webView
        if (!UrlPolicy.isInternal(tab.url) && wv != null && wv.canGoBack()) {
            wv.goBack()
            syncNavFlags(tab)
            emitState()
            return true
        }
        if (UrlPolicy.isInternal(tab.url) && wv != null && !wv.url.isNullOrBlank() && wv.url != "about:blank") {
            tab.url = wv.url ?: UrlPolicy.HOME_URL
            tab.title = wv.title?.ifBlank { tab.url } ?: tab.url
            attachActiveTabWebViewIfNeeded(tab, navigateInitial = false)
            syncNavFlags(tab)
            emitState()
            return true
        }
        return false
    }

    fun goForward(): Boolean {
        val tab = activeTab() ?: return false
        val wv = tab.webView
        if (!UrlPolicy.isInternal(tab.url) && wv != null && wv.canGoForward()) {
            wv.goForward()
            syncNavFlags(tab)
            emitState()
            return true
        }
        return false
    }

    fun reload() {
        val tab = activeTab() ?: return
        if (UrlPolicy.isInternal(tab.url)) {
            emitState()
            return
        }
        val wv = ensureWebViewForTab(tab)
        if (wv.url.isNullOrBlank() || wv.url == "about:blank") {
            wv.loadUrl(tab.url)
        } else {
            wv.reload()
        }
        emitState()
    }

    fun stopLoading() {
        val tab = activeTab() ?: return
        tab.webView?.stopLoading()
        tab.isLoading = false
        tab.progress = 100
        emitState()
    }

    fun reloadSettingsFromDb() {
        flushBlockedTrackersToDb()
        settings = database.loadSettings()
        applyCookiePolicy(settings)
        tabs.forEach { tab ->
            tab.webView?.let { wv ->
                CookieManager.getInstance().setAcceptThirdPartyCookies(
                    wv,
                    settings.cookiesEnabled && !(tab.isPrivate && settings.thirdPartyCookiesBlockedInPrivate)
                )
                if (!UrlPolicy.isInternal(tab.url)) {
                    injectCosmeticShield(wv, tab.url, force = true)
                }
            }
        }
        emitState()
    }

    fun updateSettings(newSettings: AppSettings): AppSettings {
        flushBlockedTrackersToDb()
        val liveBlocked = database.loadSettings().trackersBlocked
        val merged = newSettings.copy(trackersBlocked = maxOf(liveBlocked, newSettings.trackersBlocked))
        database.saveSettings(merged)
        reloadSettingsFromDb()
        return settings
    }

    fun clearBrowsingData(
        clearHistory: Boolean = true,
        clearCookiesAndSiteData: Boolean = true,
        clearCache: Boolean = true,
    ) {
        if (clearHistory) {
            database.clearHistory()
        }
        if (clearCookiesAndSiteData) {
            try {
                CookieManager.getInstance().removeAllCookies(null)
                CookieManager.getInstance().flush()
                WebStorage.getInstance().deleteAllData()
            } catch (_: Exception) {
            }
        }
        if (clearCache) {
            tabs.firstOrNull { it.webView != null }?.webView?.clearCache(true)
            tabs.forEach { it.webView?.clearFormData() }
        }
        emitState()
    }

    fun buildStateSnapshot(): BrowserStateSnapshot {
        val cur = activeTab()
        val curUrl = cur?.url ?: UrlPolicy.HOME_URL
        val bookmarks = bookmarksCache ?: database.listBookmarks().also { bookmarksCache = it }
        val isBm = !UrlPolicy.isInternal(curUrl) && bookmarks.any { it.url == curUrl }
        val blockedTotal = settings.trackersBlocked + pendingBlockedCount.get()

        return BrowserStateSnapshot(
            tabs = tabs.map { it.toSnapshot() },
            activeTabId = cur?.id,
            url = curUrl,
            title = cur?.title ?: "New Tab",
            isPrivate = cur?.isPrivate ?: false,
            isLoading = cur?.isLoading ?: false,
            progress = cur?.progress ?: 0,
            canGoBack = canActiveTabGoBack(),
            canGoForward = cur?.canGoForward ?: false,
            bookmarked = isBm,
            bookmarks = bookmarks,
            settings = settings.copy(trackersBlocked = blockedTotal),
            versionName = BuildConfig.VERSION_NAME,
        )
    }

    fun emitState() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            mainHandler.post { emitState() }
            return
        }
        if (stateEmitScheduled) return
        stateEmitScheduled = true
        mainHandler.postDelayed({
            stateEmitScheduled = false
            onStateChanged(buildStateSnapshot())
        }, STATE_EMIT_COALESCE_MS)
    }

    // -------------------------------------------------------------------------
    // Activity Lifecycle, Low-Memory Eviction & State Persistence
    // -------------------------------------------------------------------------

    fun onPause() {
        flushBlockedTrackersToDb()
        persistSession()
        activeTab()?.webView?.onPause()
    }

    fun onResume() {
        activeTab()?.webView?.onResume()
    }

    /**
     * Hibernates background WebViews under Android OS memory pressure so low-RAM
     * devices stay responsive without losing open tab state.
     */
    @Suppress("DEPRECATION")
    fun onTrimMemory(level: Int) {
        when {
            level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND ||
                level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL -> {
                evictExcessBackgroundWebViews(maxAllowedLive = 1)
            }
            level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW -> {
                evictExcessBackgroundWebViews(maxAllowedLive = 2)
            }
        }
    }

    private fun evictExcessBackgroundWebViews(maxAllowedLive: Int) {
        val liveTabs = tabs.filter { it.webView != null }
        if (liveTabs.size <= maxAllowedLive) return

        val evictCount = liveTabs.size - maxAllowedLive
        val candidates = liveTabs
            .filter { it.id != activeTabId }
            .sortedBy { it.lastActiveTick }
            .take(evictCount)

        for (victim in candidates) {
            hibernateTabWebView(victim)
        }
    }

    private fun hibernateTabWebView(tab: TabEntry) {
        val wv = tab.webView ?: return
        if (!tab.isPrivate) {
            val state = Bundle()
            try {
                wv.saveState(state)
                if (estimateBundleSizeBytes(state) <= MAX_SAVED_WEBVIEW_BUNDLE_BYTES) {
                    tab.savedWebViewBundle = state
                }
            } catch (_: Exception) {
            }
        }
        tab.isLoading = false
        tab.progress = 100
        destroyTabWebView(tab)
    }

    fun onSaveInstanceState(outState: Bundle) {
        flushBlockedTrackersToDb()
        persistSession()

        // Never serialize private tabs across cold process death for privacy;
        // only non-private tabs are written to `outState`, and full WebView binary history
        // is saved ONLY for the active tab (bounded < 200 KB) to prevent TransactionTooLargeException.
        val savableTabs = tabs.filter { !it.isPrivate }
        outState.putInt("nv_tab_count", savableTabs.size)
        outState.putInt("nv_active_id", activeTabId ?: -1)
        outState.putInt("nv_next_id", nextTabId)

        savableTabs.forEachIndexed { idx, tab ->
            outState.putInt("nv_t_${idx}_id", tab.id)
            outState.putString("nv_t_${idx}_url", tab.url)
            outState.putString("nv_t_${idx}_title", tab.title)
            if (tab.id == activeTabId) {
                val wvBundle = Bundle()
                try {
                    tab.webView?.saveState(wvBundle) ?: tab.savedWebViewBundle?.let { wvBundle.putAll(it) }
                    if (!wvBundle.isEmpty && estimateBundleSizeBytes(wvBundle) <= MAX_SAVED_WEBVIEW_BUNDLE_BYTES) {
                        outState.putBundle("nv_t_${idx}_wv", wvBundle)
                    }
                } catch (_: Exception) {
                }
            }
        }
    }

    private fun restoreFromInstanceState(state: Bundle): Boolean {
        val count = state.getInt("nv_tab_count", 0)
        if (count <= 0) return false
        nextTabId = state.getInt("nv_next_id", count + 1).coerceAtLeast(1)
        val savedActive = state.getInt("nv_active_id", -1)

        for (idx in 0 until count) {
            val id = state.getInt("nv_t_${idx}_id", nextTabId++)
            val url = state.getString("nv_t_${idx}_url") ?: UrlPolicy.HOME_URL
            val title = state.getString("nv_t_${idx}_title") ?: defaultTitleForUrl(url)
            val wvBundle = state.getBundle("nv_t_${idx}_wv")
            tabs.add(
                TabEntry(
                    id = id,
                    url = url,
                    title = title,
                    isPrivate = false,
                    lastActiveTick = ++accessClock,
                    savedWebViewBundle = wvBundle,
                )
            )
            if (id >= nextTabId) nextTabId = id + 1
        }

        if (tabs.isEmpty()) return false
        val activeEntry = tabs.firstOrNull { it.id == savedActive } ?: tabs.first()
        activeEntry.lastActiveTick = ++accessClock
        activeTabId = activeEntry.id
        attachActiveTabWebViewIfNeeded(activeEntry, navigateInitial = true)
        return true
    }

    fun onDestroy() {
        flushBlockedTrackersToDb()
        val hadPrivateTabs = tabs.any { it.isPrivate }
        if (hadPrivateTabs) {
            purgePrivateSessionData()
        }
        if (settings.clearOnExit) {
            database.clearHistory()
        }
        persistSession()
        exitHtmlFullscreen()
        dismissActivePopup()
        tabs.forEach { destroyTabWebView(it) }
        tabs.clear()
        mainHandler.removeCallbacksAndMessages(null)
        ioExecutor.shutdown()
        try {
            ioExecutor.awaitTermination(500, TimeUnit.MILLISECONDS)
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
        }
    }

    // -------------------------------------------------------------------------
    // Internal WebView Creation, Navigation, Security & Interception
    // -------------------------------------------------------------------------

    private fun attachActiveTabWebViewIfNeeded(tab: TabEntry, navigateInitial: Boolean) {
        contentContainer.removeAllViews()
        if (UrlPolicy.isInternal(tab.url)) {
            tab.isLoading = false
            tab.progress = 100
            tab.canGoBack = tab.webView?.url?.let { it != "about:blank" } == true
            return
        }

        val wv = ensureWebViewForTab(tab)
        (wv.parent as? ViewGroup)?.removeView(wv)
        contentContainer.addView(
            wv,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        val bundle = tab.savedWebViewBundle
        if (bundle != null) {
            tab.savedWebViewBundle = null
            if (wv.restoreState(bundle) == null && navigateInitial) {
                loadUrlIntoTab(tab, tab.url)
            }
        } else if (navigateInitial && (wv.url.isNullOrBlank() || wv.url == "about:blank")) {
            loadUrlIntoTab(tab, tab.url)
        }
        syncNavFlags(tab)
    }

    private fun loadUrlIntoTab(tab: TabEntry, rawTarget: String) {
        when (val decision = UrlPolicy.evaluateNavigation(
            rawUrl = rawTarget,
            stripTracking = settings.stripTracking,
            httpsUpgrade = settings.httpsUpgrade,
        )) {
            is UrlPolicy.NavigationDecision.OpenInternalPage -> {
                tab.url = decision.internalUrl
                tab.title = defaultTitleForUrl(decision.internalUrl)
                tab.isLoading = false
                tab.progress = 100
                tab.canGoBack = tab.webView?.url?.let { it != "about:blank" } == true
                if (tab.id == activeTabId) {
                    contentContainer.removeAllViews()
                    onOpenInternalRoute(decision.internalUrl)
                }
            }
            is UrlPolicy.NavigationDecision.LoadWebUrl -> {
                if (decision.wasModified) {
                    recordTrackerBlocked()
                }
                tab.url = decision.url
                tab.isLoading = true
                tab.progress = 10
                val wv = ensureWebViewForTab(tab)
                if (tab.id == activeTabId && wv.parent != contentContainer) {
                    (wv.parent as? ViewGroup)?.removeView(wv)
                    contentContainer.removeAllViews()
                    contentContainer.addView(
                        wv,
                        FrameLayout.LayoutParams(
                            FrameLayout.LayoutParams.MATCH_PARENT,
                            FrameLayout.LayoutParams.MATCH_PARENT
                        )
                    )
                }
                wv.loadUrl(decision.url)
            }
            is UrlPolicy.NavigationDecision.PromptExternalApp -> {
                promptExternalIntent(decision.scheme, decision.rawUri)
            }
            is UrlPolicy.NavigationDecision.Blocked -> {
                onToast(decision.reason)
            }
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun ensureWebViewForTab(tab: TabEntry): WebView {
        tab.webView?.let { return it }

        val wv = WebView(activityContext).apply {
            setBackgroundColor(Color.parseColor("#101115"))
            isFocusable = true
            isFocusableInTouchMode = true
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                @Suppress("DEPRECATION")
                databaseEnabled = !tab.isPrivate
                mediaPlaybackRequiresUserGesture = false
                loadsImagesAutomatically = true
                useWideViewPort = true
                loadWithOverviewMode = true
                builtInZoomControls = true
                displayZoomControls = false
                setSupportZoom(true)
                setSupportMultipleWindows(true)
                javaScriptCanOpenWindowsAutomatically = false
                allowFileAccess = false
                allowContentAccess = false
                @Suppress("DEPRECATION")
                allowFileAccessFromFileURLs = false
                @Suppress("DEPRECATION")
                allowUniversalAccessFromFileURLs = false
                mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                cacheMode = if (tab.isPrivate) WebSettings.LOAD_NO_CACHE else WebSettings.LOAD_DEFAULT
                @Suppress("DEPRECATION")
                saveFormData = false
                setGeolocationEnabled(false)
                safeBrowsingEnabled = true
                userAgentString = "$userAgentString NuvoraMobile/${BuildConfig.VERSION_NAME}"
            }
        }

        CookieManager.getInstance().setAcceptThirdPartyCookies(
            wv,
            settings.cookiesEnabled && !(tab.isPrivate && settings.thirdPartyCookiesBlockedInPrivate)
        )

        wv.webViewClient = createTabWebViewClient(tab)
        wv.webChromeClient = createTabWebChromeClient(tab)

        wv.setDownloadListener { url, userAgent, contentDisposition, mimetype, _ ->
            downloadController.enqueueDownload(
                rawUrl = url,
                userAgent = userAgent,
                contentDisposition = contentDisposition,
                mimeType = mimetype,
            )
        }

        wv.setOnLongClickListener {
            handleWebViewLongPress(wv, tab)
        }

        tab.webView = wv
        return wv
    }

    private fun inferResourceType(request: WebResourceRequest): AdblockEngine.ResourceType {
        if (request.isForMainFrame) return AdblockEngine.ResourceType.DOCUMENT
        val headers = request.requestHeaders
        val destination = headers["Sec-Fetch-Dest"]?.lowercase().orEmpty()
        when (destination) {
            "script", "worker", "sharedworker" -> return AdblockEngine.ResourceType.SCRIPT
            "image" -> return AdblockEngine.ResourceType.IMAGE
            "style" -> return AdblockEngine.ResourceType.STYLESHEET
            "iframe", "frame", "document" -> return AdblockEngine.ResourceType.SUBDOCUMENT
            "font" -> return AdblockEngine.ResourceType.FONT
            "audio", "video", "track" -> return AdblockEngine.ResourceType.MEDIA
            "empty" -> return AdblockEngine.ResourceType.XMLHTTPREQUEST
            "websocket" -> return AdblockEngine.ResourceType.WEBSOCKET
        }

        val accept = headers["Accept"]?.lowercase().orEmpty()
        when {
            accept.startsWith("image/") -> return AdblockEngine.ResourceType.IMAGE
            accept.startsWith("text/css") -> return AdblockEngine.ResourceType.STYLESHEET
            accept.startsWith("text/html") || accept.startsWith("application/xhtml") ->
                return AdblockEngine.ResourceType.SUBDOCUMENT
            accept.startsWith("video/") || accept.startsWith("audio/") ->
                return AdblockEngine.ResourceType.MEDIA
            accept.startsWith("font/") || accept.contains("font/") ->
                return AdblockEngine.ResourceType.FONT
            accept.contains("javascript") -> return AdblockEngine.ResourceType.SCRIPT
            accept.startsWith("application/json") -> return AdblockEngine.ResourceType.XMLHTTPREQUEST
        }

        val path = request.url?.path?.lowercase().orEmpty()
        return when {
            path.endsWith(".js") || path.endsWith(".mjs") -> AdblockEngine.ResourceType.SCRIPT
            path.endsWith(".css") -> AdblockEngine.ResourceType.STYLESHEET
            path.endsWith(".png") || path.endsWith(".jpg") || path.endsWith(".jpeg") ||
                path.endsWith(".gif") || path.endsWith(".webp") || path.endsWith(".svg") ||
                path.endsWith(".avif") || path.endsWith(".ico") -> AdblockEngine.ResourceType.IMAGE
            path.endsWith(".woff") || path.endsWith(".woff2") || path.endsWith(".ttf") ||
                path.endsWith(".otf") -> AdblockEngine.ResourceType.FONT
            path.endsWith(".mp4") || path.endsWith(".webm") || path.endsWith(".m3u8") ||
                path.endsWith(".mp3") || path.endsWith(".m4a") -> AdblockEngine.ResourceType.MEDIA
            else -> AdblockEngine.ResourceType.OTHER
        }
    }

    private fun createTabWebViewClient(tab: TabEntry): WebViewClient = object : WebViewClient() {

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val rawUrl = request.url?.toString().orEmpty()
            if (rawUrl.isBlank()) return false

            if (!request.isForMainFrame) {
                val scheme = request.url?.scheme?.lowercase().orEmpty()
                return scheme != "http" && scheme != "https" && scheme != "about" && scheme != "blob" && scheme != "data"
            }

            return when (val decision = UrlPolicy.evaluateNavigation(
                rawUrl = rawUrl,
                stripTracking = settings.stripTracking,
                httpsUpgrade = settings.httpsUpgrade,
            )) {
                is UrlPolicy.NavigationDecision.LoadWebUrl -> {
                    if (request.hasGesture() && AuthPopupPolicy.requiresExternalBrowserForOAuth(decision.url)) {
                        openInExternalAuthBrowser(decision.url)
                        return true
                    }
                    if (decision.wasModified) {
                        recordTrackerBlocked()
                        tab.url = decision.url
                        view.loadUrl(decision.url)
                        emitState()
                        true
                    } else {
                        false
                    }
                }
                is UrlPolicy.NavigationDecision.OpenInternalPage -> {
                    loadUrlIntoTab(tab, decision.internalUrl)
                    emitState()
                    true
                }
                is UrlPolicy.NavigationDecision.PromptExternalApp -> {
                    if (request.hasGesture()) {
                        promptExternalIntent(decision.scheme, decision.rawUri)
                    }
                    true
                }
                is UrlPolicy.NavigationDecision.Blocked -> {
                    true
                }
            }
        }

        override fun shouldInterceptRequest(
            view: WebView,
            request: WebResourceRequest,
        ): WebResourceResponse? {
            if (!settings.adblockEnabled) return null
            val reqUrl = request.url?.toString() ?: return null
            if (request.isForMainFrame) return null

            val pageUrlSnapshot = tab.url
            val resourceType = inferResourceType(request)
            if (adblockEngine.shouldBlock(reqUrl, pageUrlSnapshot, isMainFrame = false, resourceType = resourceType)) {
                recordTrackerBlocked()
                return WebResourceResponse(
                    "text/plain",
                    "UTF-8",
                    204,
                    "No Content",
                    mapOf("Access-Control-Allow-Origin" to "*", "Cache-Control" to "no-store"),
                    ByteArrayInputStream(ByteArray(0))
                )
            }
            return null
        }

        override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
            val actualUrl = url ?: return
            if (actualUrl != "about:blank") {
                tab.url = actualUrl
            }
            tab.isLoading = true
            tab.progress = 15
            syncNavFlags(tab)
            if (settings.adblockEnabled) {
                injectCosmeticShield(view, actualUrl, force = true)
            }
            emitState()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
            if (!url.isNullOrBlank() && url != "about:blank") {
                tab.url = url
            }
            syncNavFlags(tab)
            persistSession()
            emitState()
        }

        override fun onPageFinished(view: WebView, url: String?) {
            val actualUrl = url ?: tab.url
            if (actualUrl != "about:blank") {
                tab.url = actualUrl
            }
            val viewTitle = view.title?.trim().orEmpty()
            if (viewTitle.isNotEmpty() && viewTitle != "about:blank") {
                tab.title = viewTitle
            } else if (tab.title.isBlank() || tab.title == "New Tab") {
                tab.title = actualUrl
            }
            tab.isLoading = false
            tab.progress = 100
            syncNavFlags(tab)

            if (settings.adblockEnabled) {
                injectCosmeticShield(view, actualUrl, force = true)
            }

            val historyUrl = actualUrl
            val historyTitle = tab.title
            if (!tab.isPrivate &&
                (historyUrl.startsWith("https://", ignoreCase = true) ||
                    historyUrl.startsWith("http://", ignoreCase = true)) &&
                !UrlPolicy.isInternal(historyUrl)
            ) {
                ioExecutor.execute {
                    try {
                        database.addHistory(historyUrl, historyTitle, isPrivateMode = false)
                    } catch (_: Exception) {
                    }
                }
            }

            ioExecutor.execute {
                try {
                    CookieManager.getInstance().flush()
                } catch (_: Exception) {
                }
            }
            persistSession()
            emitState()
        }

        override fun onReceivedSslError(
            view: WebView,
            handler: SslErrorHandler,
            error: SslError,
        ) {
            // Security rule: NEVER proceed past invalid SSL certificates automatically.
            handler.cancel()
            tab.isLoading = false
            tab.progress = 100
            onToast("Blocked insecure connection (invalid SSL certificate).")
            emitState()
        }

        override fun onRenderProcessGone(
            view: WebView,
            detail: RenderProcessGoneDetail?,
        ): Boolean {
            // Returning true prevents Android from terminating the browser app when
            // a WebView renderer process crashes or is reclaimed under low RAM.
            if (tab.id == activeTabId) {
                exitHtmlFullscreen()
            }
            tab.isLoading = false
            tab.progress = 100
            destroyTabWebView(tab)

            if (tab.id == activeTabId && !UrlPolicy.isInternal(tab.url)) {
                onToast("Tab recovered after system memory cleanup.")
                attachActiveTabWebViewIfNeeded(tab, navigateInitial = true)
            }
            emitState()
            return true
        }
    }

    private fun createTabWebChromeClient(tab: TabEntry): WebChromeClient = object : WebChromeClient() {

        override fun onProgressChanged(view: WebView, newProgress: Int) {
            val progress = newProgress.coerceIn(0, 100)
            tab.progress = progress
            tab.isLoading = progress < 100
            if (progress >= 65 && settings.adblockEnabled) {
                injectCosmeticShield(view, tab.url)
            }
            if (tab.id != activeTabId) return

            // Coalesce progress ticks: a page fires dozens of them and each one
            // rebuilds the bridge snapshot. Emit on 5% steps or every 150 ms.
            val now = SystemClock.elapsedRealtime()
            if (progress == 100 ||
                progress - lastProgressEmitValue >= 5 ||
                now - lastProgressEmitAt >= PROGRESS_EMIT_INTERVAL_MS
            ) {
                lastProgressEmitValue = progress
                lastProgressEmitAt = now
                emitState()
            }
        }

        override fun onReceivedTitle(view: WebView, title: String?) {
            val clean = title?.trim().orEmpty()
            if (clean.isNotEmpty() && clean != "about:blank" && !UrlPolicy.isInternal(tab.url)) {
                tab.title = clean
                emitState()
            }
        }

        override fun onCreateWindow(
            view: WebView,
            isDialog: Boolean,
            isUserGesture: Boolean,
            resultMsg: Message?,
        ): Boolean {
            if (!isUserGesture || resultMsg == null) return false
            val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false

            dismissActivePopup()

            val popupWv = createControlledPopupWebView(tab)
            val popupDialog = buildPopupDialog(popupWv)
            activePopupWebView = popupWv
            activePopupDialog = popupDialog

            popupDialog.setOnDismissListener {
                destroyPopupWebView(popupWv)
                if (activePopupWebView === popupWv) {
                    activePopupWebView = null
                    activePopupDialog = null
                    activePopupTitleView = null
                }
            }
            popupDialog.show()

            transport.webView = popupWv
            resultMsg.sendToTarget()
            return true
        }

        override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
            if (view == null) return
            if (tab.id != activeTabId || customFullscreenView != null) {
                callback?.onCustomViewHidden()
                return
            }
            customFullscreenView = view
            customFullscreenCallback = callback
            fullscreenContainer.keepScreenOn = true
            fullscreenContainer.removeAllViews()
            fullscreenContainer.addView(
                view,
                FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.MATCH_PARENT
                )
            )
            fullscreenContainer.visibility = View.VISIBLE
            onFullscreenChanged(true)
        }

        override fun onHideCustomView() {
            cleanupFullscreenView()
        }
    }

    private fun cleanupFullscreenView() {
        fullscreenContainer.keepScreenOn = false
        fullscreenContainer.removeAllViews()
        fullscreenContainer.visibility = View.GONE
        customFullscreenView = null
        customFullscreenCallback = null
        onFullscreenChanged(false)
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun createControlledPopupWebView(openerTab: TabEntry): WebView {
        val popupWv = WebView(activityContext).apply {
            setBackgroundColor(Color.parseColor("#101115"))
            isFocusable = true
            isFocusableInTouchMode = true
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                @Suppress("DEPRECATION")
                databaseEnabled = !openerTab.isPrivate
                allowFileAccess = false
                allowContentAccess = false
                @Suppress("DEPRECATION")
                allowFileAccessFromFileURLs = false
                @Suppress("DEPRECATION")
                allowUniversalAccessFromFileURLs = false
                setSupportMultipleWindows(false)
                javaScriptCanOpenWindowsAutomatically = false
                mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                cacheMode = if (openerTab.isPrivate) WebSettings.LOAD_NO_CACHE else WebSettings.LOAD_DEFAULT
                @Suppress("DEPRECATION")
                saveFormData = false
                setGeolocationEnabled(false)
                safeBrowsingEnabled = true
            }
        }
        // SECURITY: Never attach @JavascriptInterface or privileged tokens to popup WebViews.
        CookieManager.getInstance().setAcceptThirdPartyCookies(
            popupWv,
            settings.cookiesEnabled && !(openerTab.isPrivate && settings.thirdPartyCookiesBlockedInPrivate)
        )

        popupWv.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val rawUrl = request.url?.toString().orEmpty()
                if (rawUrl.isBlank()) return false
                if (!request.isForMainFrame) {
                    val scheme = request.url?.scheme?.lowercase().orEmpty()
                    return scheme != "http" && scheme != "https" && scheme != "about" && scheme != "blob" && scheme != "data"
                }
                if (!AuthPopupPolicy.isSafePopupUrl(rawUrl)) {
                    onToast("Blocked unsafe popup navigation.")
                    return true
                }
                val blocked = settings.adblockEnabled &&
                    rawUrl != "about:blank" &&
                    adblockEngine.shouldBlockPopup(rawUrl, openerTab.url)
                if (blocked) {
                    recordTrackerBlocked()
                    emitState()
                    dismissActivePopup()
                    return true
                }
                if (AuthPopupPolicy.requiresExternalBrowserForOAuth(rawUrl)) {
                    dismissActivePopup()
                    openInExternalAuthBrowser(rawUrl)
                    return true
                }
                return when (val decision = UrlPolicy.evaluateNavigation(
                    rawUrl = rawUrl,
                    stripTracking = settings.stripTracking,
                    httpsUpgrade = settings.httpsUpgrade,
                )) {
                    is UrlPolicy.NavigationDecision.LoadWebUrl -> {
                        if (decision.wasModified) {
                            recordTrackerBlocked()
                            view.loadUrl(decision.url)
                            true
                        } else {
                            false
                        }
                    }
                    is UrlPolicy.NavigationDecision.PromptExternalApp -> {
                        if (request.hasGesture()) {
                            promptExternalIntent(decision.scheme, decision.rawUri)
                        }
                        true
                    }
                    else -> true
                }
            }

            override fun shouldInterceptRequest(
                view: WebView,
                request: WebResourceRequest,
            ): WebResourceResponse? {
                if (!settings.adblockEnabled) return null
                val reqUrl = request.url?.toString() ?: return null
                if (request.isForMainFrame) return null
                val resourceType = inferResourceType(request)
                if (adblockEngine.shouldBlock(reqUrl, view.url ?: openerTab.url, isMainFrame = false, resourceType = resourceType)) {
                    recordTrackerBlocked()
                    return WebResourceResponse(
                        "text/plain",
                        "UTF-8",
                        204,
                        "No Content",
                        mapOf("Access-Control-Allow-Origin" to "*", "Cache-Control" to "no-store"),
                        ByteArrayInputStream(ByteArray(0))
                    )
                }
                return null
            }

            override fun onReceivedSslError(
                view: WebView,
                handler: SslErrorHandler,
                error: SslError,
            ) {
                handler.cancel()
                onToast("Blocked insecure popup connection (invalid SSL certificate).")
                dismissActivePopup()
            }

            override fun onRenderProcessGone(
                view: WebView,
                detail: RenderProcessGoneDetail?,
            ): Boolean {
                dismissActivePopup()
                return true
            }
        }

        popupWv.webChromeClient = object : WebChromeClient() {
            override fun onReceivedTitle(view: WebView, title: String?) {
                val clean = title?.trim().orEmpty()
                if (clean.isNotEmpty() && clean != "about:blank") {
                    activePopupTitleView?.text = clean
                }
            }

            override fun onCloseWindow(window: WebView?) {
                dismissActivePopup()
            }
        }
        return popupWv
    }

    private fun buildPopupDialog(popupWv: WebView): Dialog {
        val density = activityContext.resources.displayMetrics.density
        val padH = (14 * density).toInt()
        val padV = (10 * density).toInt()

        val root = LinearLayout(activityContext).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#16181E"))
        }

        val header = LinearLayout(activityContext).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#1C1E24"))
            setPadding(padH, padV, padH, padV)
        }

        val titleView = TextView(activityContext).apply {
            text = "Secure sign-in"
            setTextColor(Color.parseColor("#E4E6EB"))
            textSize = 14f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        activePopupTitleView = titleView

        val closeBtn = TextView(activityContext).apply {
            text = "Close"
            setTextColor(Color.parseColor("#A5B4FC"))
            textSize = 13f
            setPadding((10 * density).toInt(), (4 * density).toInt(), (4 * density).toInt(), (4 * density).toInt())
            setOnClickListener { dismissActivePopup() }
        }

        header.addView(titleView)
        header.addView(closeBtn)
        root.addView(
            header,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        )
        root.addView(
            popupWv,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
        )

        return Dialog(activityContext).apply {
            requestWindowFeature(Window.FEATURE_NO_TITLE)
            setContentView(root)
            setCancelable(true)
            setCanceledOnTouchOutside(false)
            window?.setLayout(
                (activityContext.resources.displayMetrics.widthPixels * 0.94f).toInt(),
                (activityContext.resources.displayMetrics.heightPixels * 0.84f).toInt()
            )
            window?.setBackgroundDrawableResource(android.R.color.transparent)
        }
    }

    private fun dismissActivePopup() {
        val dialog = activePopupDialog
        val wv = activePopupWebView
        activePopupDialog = null
        activePopupWebView = null
        activePopupTitleView = null
        try {
            dialog?.dismiss()
        } catch (_: Exception) {
        }
        if (wv != null) {
            destroyPopupWebView(wv)
        }
    }

    private fun destroyPopupWebView(wv: WebView) {
        try {
            (wv.parent as? ViewGroup)?.removeView(wv)
            wv.stopLoading()
            wv.onPause()
            wv.clearHistory()
            wv.webChromeClient = null
            wv.removeAllViews()
            wv.destroy()
        } catch (_: Exception) {
        }
    }

    /**
     * Routes OAuth flows requiring an external user agent (such as Google sign-in)
     * to Android Custom Tabs or an external system browser.
     * Never targets Nuvora itself to prevent redirect loops.
     */
    private fun openInExternalAuthBrowser(rawUrl: String) {
        if (!AuthPopupPolicy.isSafePopupUrl(rawUrl) || rawUrl.equals("about:blank", ignoreCase = true)) {
            onToast("Blocked unsafe sign-in URL.")
            return
        }
        val uri = try {
            Uri.parse(rawUrl)
        } catch (_: Exception) {
            onToast("Invalid sign-in URL.")
            return
        }

        val pm = activityContext.packageManager
        val viewIntent = Intent(Intent.ACTION_VIEW, uri).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
        }
        val candidates = try {
            pm.queryIntentActivities(viewIntent, PackageManager.MATCH_DEFAULT_ONLY)
                .map { it.activityInfo.packageName }
                .filter { pkg -> pkg != activityContext.packageName }
        } catch (_: Exception) {
            emptyList()
        }

        val targetPkg = candidates.firstOrNull { pkg ->
            val ctIntent = Intent("android.support.customtabs.action.CustomTabsService").setPackage(pkg)
            try {
                pm.resolveService(ctIntent, 0) != null
            } catch (_: Exception) {
                false
            }
        } ?: candidates.firstOrNull()

        if (targetPkg == null) {
            onToast("No external browser is available to complete sign-in.")
            return
        }

        val authIntent = Intent(Intent.ACTION_VIEW, uri).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
            setPackage(targetPkg)
            // Standard Custom Tabs session extra (falls back cleanly if browser ignores it).
            putExtras(
                Bundle().apply {
                    putBinder("android.support.customtabs.extra.SESSION", null)
                }
            )
            putExtra("android.support.customtabs.extra.TITLE_VISIBILITY", 1)
        }
        try {
            activityContext.startActivity(authIntent)
            onToast("Opening sign-in in your browser.")
        } catch (_: Exception) {
            onToast("Could not open external browser for sign-in.")
        }
    }

    private fun handleWebViewLongPress(wv: WebView, openerTab: TabEntry): Boolean {
        val hit = wv.hitTestResult
        val type = hit.type
        val extra = hit.extra?.trim().orEmpty()
        if (extra.isEmpty()) return false

        val isLink = type == WebView.HitTestResult.SRC_ANCHOR_TYPE ||
            type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE
        val isImage = type == WebView.HitTestResult.IMAGE_TYPE ||
            type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE

        if (!isLink && !isImage) return false
        if (!UrlPolicy.isValidDownloadUrl(extra)) {
            return false
        }

        val labels = ArrayList<String>()
        val actions = ArrayList<() -> Unit>()

        if (isLink) {
            labels.add("Open in new tab")
            actions.add {
                createTab(extra, isPrivate = openerTab.isPrivate, select = true)
                onToast("Opened in new tab")
            }

            labels.add("Open in private tab")
            actions.add {
                createTab(extra, isPrivate = true, select = true)
                onToast("Opened in private tab")
            }
        }

        labels.add(if (isImage && !isLink) "Copy image URL" else "Copy link address")
        actions.add {
            val cm = activityContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText("Nuvora URL", extra))
            onToast("Copied to clipboard")
        }

        labels.add("Share link")
        actions.add {
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                setType("text/plain")
                putExtra(Intent.EXTRA_TEXT, extra)
            }
            activityContext.startActivity(Intent.createChooser(shareIntent, "Share via"))
        }

        labels.add(if (isImage) "Download image" else "Download link")
        actions.add {
            downloadController.enqueueDownload(rawUrl = extra)
        }

        AlertDialog.Builder(activityContext)
            .setTitle(extra.take(96))
            .setItems(labels.toTypedArray()) { _, which ->
                actions.getOrNull(which)?.invoke()
            }
            .show()
        return true
    }

    private fun promptExternalIntent(scheme: String, rawUri: String) {
        val parsedIntent = try {
            if (scheme == "intent") {
                Intent.parseUri(rawUri, Intent.URI_INTENT_SCHEME).apply {
                    component = null
                    selector = null
                    addCategory(Intent.CATEGORY_BROWSABLE)
                }
            } else {
                Intent(Intent.ACTION_VIEW, Uri.parse(rawUri)).apply {
                    addCategory(Intent.CATEGORY_BROWSABLE)
                }
            }
        } catch (_: Exception) {
            null
        } ?: return

        val fallbackUrl = parsedIntent.getStringExtra("browser_fallback_url")?.trim()

        if (parsedIntent.`package` == activityContext.packageName) return

        AlertDialog.Builder(activityContext)
            .setTitle("Open external application?")
            .setMessage("This page wants to open another app for:\n${rawUri.take(140)}")
            .setPositiveButton("Open") { _, _ ->
                try {
                    activityContext.startActivity(parsedIntent)
                } catch (_: Exception) {
                    if (!fallbackUrl.isNullOrBlank()) {
                        val decision = UrlPolicy.evaluateNavigation(
                            rawUrl = fallbackUrl,
                            stripTracking = settings.stripTracking,
                            httpsUpgrade = settings.httpsUpgrade,
                        )
                        if (decision is UrlPolicy.NavigationDecision.LoadWebUrl) {
                            navigate(decision.url)
                            return@setPositiveButton
                        }
                    }
                    onToast("No installed app can open this $scheme link.")
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun injectCosmeticShield(view: WebView, pageUrl: String, force: Boolean = false) {
        val key = view.hashCode().toString()
        if (!force && cosmeticInjectedUrl[key] == pageUrl) return
        val script = adblockEngine.buildShieldInjectionScript(pageUrl, settings.adblockEnabled)
        if (script.isNotEmpty()) {
            cosmeticInjectedUrl[key] = pageUrl
            view.evaluateJavascript(script, null)
        }
    }

    private fun purgePrivateSessionData() {
        try {
            CookieManager.getInstance().removeSessionCookies(null)
            CookieManager.getInstance().flush()
        } catch (_: Exception) {
        }
    }

    private fun recordTrackerBlocked() {
        val buffered = pendingBlockedCount.incrementAndGet()
        if (buffered >= 8L && flushScheduled.compareAndSet(false, true)) {
            // shouldInterceptRequest runs on WebView IO threads; DB + settings
            // writes stay on the main thread so they cannot race updateSettings().
            mainHandler.post {
                flushScheduled.set(false)
                flushBlockedTrackersToDb()
            }
        }
    }

    private fun flushBlockedTrackersToDb() {
        val delta = pendingBlockedCount.getAndSet(0L)
        if (delta > 0L) {
            val total = database.incrementTrackersBlocked(delta)
            settings = settings.copy(trackersBlocked = total)
        }
    }

    private fun applyCookiePolicy(cfg: AppSettings) {
        try {
            CookieManager.getInstance().setAcceptCookie(cfg.cookiesEnabled)
        } catch (_: Exception) {
        }
    }

    private fun syncNavFlags(tab: TabEntry) {
        val wv = tab.webView
        tab.canGoBack = wv?.canGoBack() ?: false
        tab.canGoForward = wv?.canGoForward() ?: false
    }

    private fun persistSession() {
        val nonPrivate = tabs.filter { !it.isPrivate && it.url.isNotBlank() }
        val activeNonPrivateIdx = nonPrivate.indexOfFirst { it.id == activeTabId }.coerceAtLeast(0)
        val urls = nonPrivate.map { it.url }
        val key = "$activeNonPrivateIdx|${urls.joinToString("\n")}"
        if (key == lastPersistedSessionKey) return
        lastPersistedSessionKey = key
        database.saveSession(urls, activeNonPrivateIdx)
    }

    private fun destroyTabWebView(tab: TabEntry) {
        val wv = tab.webView ?: return
        tab.webView = null
        cosmeticInjectedUrl.remove(wv.hashCode().toString())
        try {
            (wv.parent as? ViewGroup)?.removeView(wv)
            wv.stopLoading()
            wv.onPause()
            if (tab.isPrivate) {
                wv.clearCache(false)
                wv.clearFormData()
            }
            wv.clearHistory()
            wv.webChromeClient = null
            wv.removeAllViews()
            wv.destroy()
        } catch (_: Exception) {
        }
    }

    private fun estimateBundleSizeBytes(bundle: Bundle): Int {
        val parcel = Parcel.obtain()
        return try {
            parcel.writeBundle(bundle)
            parcel.dataSize()
        } catch (_: Exception) {
            Int.MAX_VALUE
        } finally {
            parcel.recycle()
        }
    }

    companion object {
        private const val MAX_LIVE_WEBVIEWS = 5
        private const val MAX_SAVED_WEBVIEW_BUNDLE_BYTES = 180_000
        private const val STATE_EMIT_COALESCE_MS = 60L
        private const val PROGRESS_EMIT_INTERVAL_MS = 150L

        fun defaultTitleForUrl(url: String): String = when {
            UrlPolicy.isNewTab(url) -> "New Tab"
            url.startsWith(UrlPolicy.SETTINGS_URL) -> "Settings"
            url.startsWith(UrlPolicy.HISTORY_URL) -> "History"
            url.startsWith(UrlPolicy.BOOKMARKS_URL) -> "Bookmarks"
            url.startsWith(UrlPolicy.DOWNLOADS_URL) -> "Downloads"
            else -> url
        }
    }
}
