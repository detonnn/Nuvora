package com.nuvora.browser

import android.annotation.SuppressLint
import android.app.SearchManager
import android.app.role.RoleManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.inputmethod.InputMethodManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.nuvora.browser.bridge.NuvoraJsBridge
import com.nuvora.browser.core.AdblockEngine
import com.nuvora.browser.core.FilterListStore
import com.nuvora.browser.core.FilterListUpdater
import com.nuvora.browser.core.SuggestionEngine
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.downloads.DownloadController
import com.nuvora.browser.engine.BrowserEngineController
import com.nuvora.browser.model.BrowserStateSnapshot
import com.nuvora.browser.pulse.PulseController
import com.nuvora.browser.pulse.PulseIntents
import com.nuvora.browser.pulse.PulsePolicy
import com.nuvora.browser.storage.NuvoraDatabase
import android.Manifest
import java.io.ByteArrayInputStream
import java.security.SecureRandom

class MainActivity : AppCompatActivity() {

    private lateinit var rootLayout: FrameLayout
    private lateinit var contentContainer: FrameLayout
    private lateinit var fullscreenContainer: FrameLayout
    private var uiWebView: WebView? = null

    private lateinit var database: NuvoraDatabase
    private lateinit var adblockEngine: AdblockEngine
    private lateinit var suggestionEngine: SuggestionEngine
    private lateinit var downloadController: DownloadController
    private lateinit var browserEngine: BrowserEngineController
    private lateinit var pulseController: PulseController
    private var filterListUpdater: FilterListUpdater? = null

    private val sessionToken: String by lazy { generateSessionToken() }
    private var uiReady: Boolean = false
    private var isUiOverlayExpanded: Boolean = false
    private var isImeVisible: Boolean = false
    private var pendingStateJson: String? = null
    private var pendingFileChooserCallback: ValueCallback<Array<Uri>>? = null
    private val uiRecoveryGuard = TrustedUiRecoveryGuard()

    private val storagePermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        downloadController.onStoragePermissionResult(granted)
    }

    private val defaultBrowserRoleLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { _ ->
        // System default browser selection completed or dismissed by user
    }

    private val notificationPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (::pulseController.isInitialized) {
            pulseController.onPermissionResult(granted)
        }
    }

    private val fileChooserLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri: Uri? ->
        val callback = pendingFileChooserCallback
        pendingFileChooserCallback = null
        if (uri != null) {
            callback?.onReceiveValue(arrayOf(uri))
        } else {
            callback?.onReceiveValue(null)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Enable edge-to-edge layout and manage status/navigation/IME insets explicitly
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT < 35) {
            @Suppress("DEPRECATION")
            window.statusBarColor = Color.parseColor("#0D0E11")
            @Suppress("DEPRECATION")
            window.navigationBarColor = Color.parseColor("#1C1E24")
        }
        WindowInsetsControllerCompat(window, window.decorView).apply {
            isAppearanceLightStatusBars = false
            isAppearanceLightNavigationBars = false
        }

        database = NuvoraDatabase(this)
        adblockEngine = loadBundledAdblockEngine()
        suggestionEngine = SuggestionEngine()
        downloadController = DownloadController(
            context = this,
            database = database,
            onRequestLegacyStoragePermission = {
                storagePermissionLauncher.launch(android.Manifest.permission.WRITE_EXTERNAL_STORAGE)
            },
            onToastFeedback = ::showToast
        )
        downloadController.registerCompletionReceiver()

        buildViewHierarchy()

        browserEngine = BrowserEngineController(
            activityContext = this,
            contentContainer = contentContainer,
            fullscreenContainer = fullscreenContainer,
            database = database,
            adblockEngine = adblockEngine,
            downloadController = downloadController,
            onStateChanged = ::onBrowserStateUpdated,
            onFullscreenChanged = ::onHtmlFullscreenChanged,
            onToast = ::showToast,
            onOpenInternalRoute = { _ ->
                updateUiViewportLayout()
            }
        )

        pulseController = PulseController(
            activity = this,
            uiWebViewProvider = { uiWebView },
            requestNotificationPermission = {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                }
            },
            onToast = ::showToast,
        )
        pulseController.onCreate()

        setupTrustedUiWebView()
        setupBackNavigation()

        val initialIntentUrl = extractNavigableUrlFromIntent(intent)
        val initialPulseTarget = extractPulseTargetFromIntent(intent)
        browserEngine.initializeTabs(savedInstanceState, initialIntentUrl)
        if (savedInstanceState == null && !initialPulseTarget.isNullOrBlank()) {
            browserEngine.createTab(initialPulseTarget, isPrivate = false, select = true)
        }
        updateUiViewportLayout()

        filterListUpdater = FilterListUpdater(this) { updatedEngine ->
            if (browserEngineInitialized()) {
                browserEngine.replaceAdblockEngine(updatedEngine)
            }
        }.also { it.updateIfStale() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val pulseTarget = extractPulseTargetFromIntent(intent)
        if (!pulseTarget.isNullOrBlank()) {
            browserEngine.createTab(pulseTarget, isPrivate = false, select = true)
            isUiOverlayExpanded = false
            updateUiViewportLayout()
            return
        }
        val incomingUrl = extractNavigableUrlFromIntent(intent)
        if (!incomingUrl.isNullOrBlank()) {
            browserEngine.createTab(incomingUrl, isPrivate = false, select = true)
            isUiOverlayExpanded = false
            updateUiViewportLayout()
        }
    }

    override fun onResume() {
        super.onResume()
        uiWebView?.onResume()
        browserEngine.onResume()
        if (::pulseController.isInitialized) {
            pulseController.onResume()
        }
    }

    override fun onPause() {
        browserEngine.onPause()
        uiWebView?.onPause()
        super.onPause()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (browserEngineInitialized()) {
            browserEngine.onTrimMemory(level)
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        browserEngine.onSaveInstanceState(outState)
    }

    override fun onDestroy() {
        downloadController.unregisterCompletionReceiver()
        filterListUpdater?.shutdown()
        filterListUpdater = null
        suggestionEngine.shutdown()
        browserEngine.onDestroy()
        uiWebView?.let { wv ->
            rootLayout.removeView(wv)
            wv.stopLoading()
            wv.removeJavascriptInterface(BRIDGE_NAME)
            wv.destroy()
        }
        uiWebView = null
        database.close()
        super.onDestroy()
    }

    // -------------------------------------------------------------------------
    // Native Layout & Edge-to-Edge WindowInsets (Status Bar, Nav Bar, Cutout, IME)
    // -------------------------------------------------------------------------

    private fun buildViewHierarchy() {
        val barHeightPx = dpToPx(MOBILE_BOTTOM_BAR_DP)

        rootLayout = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#101115"))
        }

        contentContainer = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#101115"))
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            ).apply {
                bottomMargin = barHeightPx
            }
        }

        val uiWv = WebView(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            isFocusable = true
            isFocusableInTouchMode = true
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
                Gravity.BOTTOM
            )
        }
        uiWebView = uiWv

        fullscreenContainer = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            visibility = View.GONE
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        }

        rootLayout.addView(contentContainer)
        rootLayout.addView(uiWv)
        rootLayout.addView(fullscreenContainer)
        setContentView(rootLayout)

        ViewCompat.setOnApplyWindowInsetsListener(rootLayout) { view, windowInsets ->
            if (browserEngineInitialized() && browserEngine.isHtmlFullscreenActive()) {
                isImeVisible = false
                view.setPadding(0, 0, 0, 0)
            } else {
                val sysAndCutout = windowInsets.getInsets(
                    WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
                )
                val ime = windowInsets.getInsets(WindowInsetsCompat.Type.ime())
                val imeNowVisible = windowInsets.isVisible(WindowInsetsCompat.Type.ime()) && ime.bottom > sysAndCutout.bottom
                if (imeNowVisible != isImeVisible) {
                    isImeVisible = imeNowVisible
                    if (browserEngineInitialized()) {
                        updateUiViewportLayout()
                    }
                }
                val bottomInset = maxOf(sysAndCutout.bottom, ime.bottom)
                view.setPadding(
                    sysAndCutout.left,
                    sysAndCutout.top,
                    sysAndCutout.right,
                    bottomInset
                )
            }
            WindowInsetsCompat.CONSUMED
        }
    }

    private fun browserEngineInitialized(): Boolean = ::browserEngine.isInitialized

    private fun updateUiViewportLayout() {
        val uiWv = uiWebView ?: return
        if (browserEngineInitialized() && browserEngine.isHtmlFullscreenActive()) return

        val showingExternalWeb = browserEngine.isActiveTabShowingExternalWebPage()
        val fullUiMode = !showingExternalWeb || isUiOverlayExpanded

        // When typing into a form on an external website (keyboard open, no Nuvora UI overlay open),
        // collapse the 56dp bottom bar so the website form gets 100% of the viewport above the keyboard.
        val hideBottomBarForWebIme = showingExternalWeb && !isUiOverlayExpanded && isImeVisible

        contentContainer.visibility = if (showingExternalWeb) View.VISIBLE else View.GONE
        val contentLp = contentContainer.layoutParams as FrameLayout.LayoutParams
        val desiredBottomMargin = if (hideBottomBarForWebIme) 0 else dpToPx(MOBILE_BOTTOM_BAR_DP)
        if (contentLp.bottomMargin != desiredBottomMargin) {
            contentLp.bottomMargin = desiredBottomMargin
            contentContainer.layoutParams = contentLp
        }

        uiWv.visibility = if (hideBottomBarForWebIme) View.GONE else View.VISIBLE

        val desiredHeight = if (fullUiMode) {
            FrameLayout.LayoutParams.MATCH_PARENT
        } else {
            dpToPx(MOBILE_BOTTOM_BAR_DP)
        }

        val lp = uiWv.layoutParams as FrameLayout.LayoutParams
        if (lp.height != desiredHeight) {
            lp.height = desiredHeight
            lp.gravity = Gravity.BOTTOM
            uiWv.layoutParams = lp
        }
    }

    private fun handleOverlayExpandedChange(expanded: Boolean, focusInput: Boolean) {
        isUiOverlayExpanded = expanded
        updateUiViewportLayout()
        val uiWv = uiWebView ?: return
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager

        if (expanded) {
            uiWv.requestFocus()
            if (focusInput) {
                uiWv.post {
                    uiWv.requestFocus()
                    imm?.showSoftInput(uiWv, InputMethodManager.SHOW_IMPLICIT)
                }
            }
        } else {
            imm?.hideSoftInputFromWindow(uiWv.windowToken, 0)
            browserEngine.focusActiveWebView()
        }
    }

    private fun onHtmlFullscreenChanged(fullscreen: Boolean) {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        if (fullscreen) {
            contentContainer.visibility = View.GONE
            uiWebView?.visibility = View.GONE
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
            controller.systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        } else {
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            uiWebView?.visibility = View.VISIBLE
            controller.show(WindowInsetsCompat.Type.systemBars())
            updateUiViewportLayout()
        }
        ViewCompat.requestApplyInsets(rootLayout)
    }

    // -------------------------------------------------------------------------
    // Trusted Shared React UI WebView & Controlled Bridge Setup
    // -------------------------------------------------------------------------

    @SuppressLint("SetJavaScriptEnabled", "RequiresFeature")
    private fun setupTrustedUiWebView() {
        val wv = uiWebView ?: return
        uiReady = false

        val assetLoader = WebViewAssetLoader.Builder()
            .setDomain("appassets.nuvora.internal")
            .addPathHandler("/", WebViewAssetLoader.AssetsPathHandler(this))
            .build()

        wv.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            @Suppress("DEPRECATION")
            allowFileAccessFromFileURLs = false
            @Suppress("DEPRECATION")
            allowUniversalAccessFromFileURLs = false
            setSupportZoom(false)
            builtInZoomControls = false
            displayZoomControls = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        }

        val bridge = NuvoraJsBridge(
            uiWebViewProvider = { uiWebView },
            sessionToken = sessionToken,
            engine = browserEngine,
            database = database,
            suggestionEngine = suggestionEngine,
            downloadController = downloadController,
            pulseController = pulseController,
            onOverlayExpandedChanged = ::handleOverlayExpandedChange,
            onRequestDefaultBrowserRole = ::requestDefaultBrowserRole,
            onShareUrl = ::sharePageUrl
        )
        wv.addJavascriptInterface(bridge, BRIDGE_NAME)

        val tokenBootstrapJs = """
            window.__NUVORA_PLATFORM = "android";
            window.__NUVORA_SESSION_TOKEN = ${org.json.JSONObject.quote(sessionToken)};
        """.trimIndent()

        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            WebViewCompat.addDocumentStartJavaScript(
                wv,
                tokenBootstrapJs,
                setOf(UrlPolicy.TRUSTED_UI_ORIGIN)
            )
        }

        wv.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(
                view: WebView,
                request: WebResourceRequest,
            ): WebResourceResponse? {
                val reqUri = request.url ?: return null
                if (UrlPolicy.isTrustedUiUrl(reqUri.toString())) {
                    val cleanPath = reqUri.path?.trimStart('/').orEmpty()
                    val mappedUri = if (cleanPath.startsWith("ui/")) {
                        reqUri
                    } else {
                        val targetPath = if (cleanPath.isEmpty()) "ui/index.html" else "ui/$cleanPath"
                        reqUri.buildUpon().path("/$targetPath").build()
                    }
                    return assetLoader.shouldInterceptRequest(mappedUri)
                }

                // Security firewall for `uiWebView`: never allow external scripts, frames, or XHR;
                // only permit HTTPS image sub-resources (favicons & user wallpaper images).
                val scheme = reqUri.scheme?.lowercase().orEmpty()
                val accept = request.requestHeaders["Accept"]?.lowercase().orEmpty()
                val isSafeHttpsImage = !request.isForMainFrame &&
                    scheme == "https" &&
                    (accept.startsWith("image/") || reqUri.host == "www.google.com" && reqUri.path?.startsWith("/s2/favicons") == true)

                if (isSafeHttpsImage) {
                    return super.shouldInterceptRequest(view, request)
                }

                return WebResourceResponse(
                    "text/plain",
                    "UTF-8",
                    403,
                    "Forbidden",
                    emptyMap(),
                    ByteArrayInputStream(ByteArray(0))
                )
            }

            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                val url = request.url?.toString().orEmpty()
                if (UrlPolicy.isTrustedUiUrl(url)) {
                    return false
                }
                if (url.isNotBlank()) {
                    isUiOverlayExpanded = false
                    browserEngine.navigate(url)
                    updateUiViewportLayout()
                }
                return true
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
                if (UrlPolicy.isTrustedUiUrl(url)) {
                    view.evaluateJavascript(tokenBootstrapJs, null)
                }
            }

            override fun onPageFinished(view: WebView, url: String?) {
                if (UrlPolicy.isTrustedUiUrl(url)) {
                    uiReady = true
                    pendingStateJson?.let { json ->
                        pushStateToReact(json)
                    }
                    if (::pulseController.isInitialized) {
                        pulseController.pushStateToUi()
                    }
                }
            }

            override fun onRenderProcessGone(
                view: WebView,
                detail: RenderProcessGoneDetail?,
            ): Boolean {
                if (view !== uiWebView) return true
                uiReady = false
                if (!uiRecoveryGuard.allow(SystemClock.uptimeMillis())) {
                    disposeTrustedUiWebView(view)
                    showToast("Nuvora UI stopped responding. Please reopen the app.")
                    return true
                }
                recreateTrustedUiWebView(view)
                return true
            }
        }

        wv.webChromeClient = object : WebChromeClient() {
            override fun onShowFileChooser(
                webView: WebView?,
                filePathCallback: ValueCallback<Array<Uri>>?,
                fileChooserParams: FileChooserParams?,
            ): Boolean {
                pendingFileChooserCallback?.onReceiveValue(null)
                pendingFileChooserCallback = filePathCallback
                val accept = fileChooserParams?.acceptTypes?.firstOrNull { it.isNotBlank() } ?: "*/*"
                val mime = when {
                    accept.contains("html") -> "text/html"
                    accept.contains("image") -> "image/*"
                    else -> "*/*"
                }
                return try {
                    fileChooserLauncher.launch(mime)
                    true
                } catch (_: Exception) {
                    pendingFileChooserCallback = null
                    false
                }
            }
        }

        wv.loadUrl("${UrlPolicy.TRUSTED_UI_ORIGIN}/index.html?platform=android&surface=mobile")
    }

    private fun disposeTrustedUiWebView(deadView: WebView) {
        if (rootLayout.indexOfChild(deadView) >= 0) {
            rootLayout.removeView(deadView)
        }
        runCatching { deadView.stopLoading() }
        runCatching { deadView.removeJavascriptInterface(BRIDGE_NAME) }
        runCatching { deadView.destroy() }
        if (uiWebView === deadView) {
            uiWebView = null
        }
    }

    private fun recreateTrustedUiWebView(deadView: WebView) {
        if (deadView !== uiWebView) return
        val oldIndex = rootLayout.indexOfChild(deadView)
        val oldParams = deadView.layoutParams
        val newParams = if (oldParams is FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams(oldParams)
        } else {
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
                Gravity.BOTTOM
            )
        }
        val oldVisibility = deadView.visibility
        val hadFocus = deadView.hasFocus()
        disposeTrustedUiWebView(deadView)

        val newWv = WebView(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            isFocusable = true
            isFocusableInTouchMode = true
            layoutParams = newParams
            visibility = oldVisibility
        }
        uiWebView = newWv
        if (oldIndex >= 0) {
            rootLayout.addView(newWv, oldIndex, newParams)
        } else {
            rootLayout.addView(newWv, newParams)
        }
        setupTrustedUiWebView()
        updateUiViewportLayout()
        if (hadFocus) newWv.requestFocus()
    }

    private fun onBrowserStateUpdated(snapshot: BrowserStateSnapshot) {
        updateUiViewportLayout()
        val json = snapshot.toJson().toString()
        pendingStateJson = json
        if (uiReady) {
            pushStateToReact(json)
        }
    }

    private fun pushStateToReact(stateJson: String) {
        uiWebView?.evaluateJavascript(
            "window.__nuvoraPushState&&window.__nuvoraPushState($stateJson);",
            null
        )
    }

    // -------------------------------------------------------------------------
    // Android Hardware / Gesture Back Navigation
    // -------------------------------------------------------------------------

    private fun setupBackNavigation() {
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                // 1. Exit HTML5 fullscreen video first
                if (browserEngine.exitHtmlFullscreen()) return

                // 2. Ask React UI if a modal/sheet (Omnibox, Tab Switcher, Menu) is open
                val uiWv = uiWebView
                if (uiReady && uiWv != null && isUiOverlayExpanded) {
                    uiWv.evaluateJavascript(
                        "(function(){return !!(window.__nuvoraHandleBack&&window.__nuvoraHandleBack());})()"
                    ) { result ->
                        if (result != "true") {
                            handleOverlayExpandedChange(expanded = false, focusInput = false)
                            performEngineBackOrFinish()
                        }
                    }
                    return
                }

                performEngineBackOrFinish()
            }
        })
    }

    private fun performEngineBackOrFinish() {
        // 3. Navigate back in the active WebView history stack
        if (browserEngine.goBack()) return

        // 4. If on an internal sub-page (Settings, History, Bookmarks, Downloads), return to New Tab
        val activeUrl = browserEngine.activeTab()?.url.orEmpty()
        if (UrlPolicy.isInternal(activeUrl) && !UrlPolicy.isNewTab(activeUrl)) {
            browserEngine.goHome()
            return
        }

        // 5. Default system back (minimize/close activity)
        finish()
    }

    // -------------------------------------------------------------------------
    // Official Android Default Browser Role & Intent Helpers
    // -------------------------------------------------------------------------

    private fun requestDefaultBrowserRole(): Boolean {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val rm = getSystemService(RoleManager::class.java)
                if (rm != null && rm.isRoleAvailable(RoleManager.ROLE_BROWSER)) {
                    if (rm.isRoleHeld(RoleManager.ROLE_BROWSER)) {
                        showToast("Nuvora is already your default browser.")
                        return true
                    }
                    val roleIntent = rm.createRequestRoleIntent(RoleManager.ROLE_BROWSER)
                    defaultBrowserRoleLauncher.launch(roleIntent)
                    return true
                }
            }
            val settingsIntent = Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)
            startActivity(settingsIntent)
            true
        } catch (_: Exception) {
            showToast("Open Android Settings → Apps → Default apps → Browser app to select Nuvora.")
            false
        }
    }

    private fun sharePageUrl(url: String, title: String) {
        try {
            val intent = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                if (title.isNotBlank()) putExtra(Intent.EXTRA_SUBJECT, title)
                putExtra(Intent.EXTRA_TEXT, url)
            }
            startActivity(Intent.createChooser(intent, "Share page"))
        } catch (_: Exception) {
        }
    }

    private fun extractPulseTargetFromIntent(incoming: Intent?): String? {
        val target = incoming?.getStringExtra(PulseIntents.EXTRA_TARGET_URL)?.trim() ?: return null
        incoming.removeExtra(PulseIntents.EXTRA_TARGET_URL)
        return when {
            target == UrlPolicy.SETTINGS_URL -> target
            PulsePolicy.isSafeHttpsUrl(target) -> target
            else -> null
        }
    }

    private fun extractNavigableUrlFromIntent(incoming: Intent?): String? {
        if (incoming == null) return null
        return when (incoming.action) {
            Intent.ACTION_VIEW -> {
                val data = incoming.dataString?.trim()
                if (!data.isNullOrEmpty() &&
                    (data.startsWith("http://", ignoreCase = true) ||
                        data.startsWith("https://", ignoreCase = true))
                ) {
                    data
                } else {
                    null
                }
            }
            Intent.ACTION_WEB_SEARCH, Intent.ACTION_SEARCH -> {
                incoming.getStringExtra(SearchManager.QUERY)?.trim()?.takeIf { it.isNotEmpty() }
            }
            else -> null
        }
    }

    private fun loadBundledAdblockEngine(): AdblockEngine = FilterListStore.loadEngine(this)

    private fun showToast(message: String) {
        runOnUiThread {
            Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
        }
    }

    private fun dpToPx(dp: Int): Int =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            dp.toFloat(),
            resources.displayMetrics
        ).toInt()

    private fun generateSessionToken(): String {
        val bytes = ByteArray(24)
        SecureRandom().nextBytes(bytes)
        return bytes.joinToString("") { "%02x".format(it) }
    }

    companion object {
        private const val BRIDGE_NAME = "NuvoraAndroid"
        private const val MOBILE_BOTTOM_BAR_DP = 56
    }
}

internal class TrustedUiRecoveryGuard(
    private val maxAttempts: Int = 3,
    private val windowMs: Long = 30_000L,
) {
    private var windowStartMs: Long = 0L
    private var attempts: Int = 0

    fun allow(nowMs: Long): Boolean {
        if (attempts == 0 || nowMs - windowStartMs > windowMs || nowMs < windowStartMs) {
            windowStartMs = nowMs
            attempts = 0
        }
        if (attempts >= maxAttempts) return false
        attempts += 1
        return true
    }
}
