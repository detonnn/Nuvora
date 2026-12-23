package com.nuvora.browser.model

import org.json.JSONArray
import org.json.JSONObject

data class AppSettings(
    val profileName: String = "Person 1",
    val startupMode: String = "continue", // "newtab" | "continue" | "custom"
    val startupUrls: String = "https://www.google.com",
    val newtabShows: String = "dashboard", // "dashboard" | "blank"
    val theme: String = "dark", // "dark" | "midnight" | "light"
    val bookmarksBar: String = "newtab", // "newtab" | "always" | "never"
    val showTabSearch: Boolean = true,
    val showHomeButton: Boolean = true,
    val autocomplete: Boolean = true,
    val acHistory: Boolean = true,
    val acBookmarks: Boolean = true,
    val acQuickCmds: Boolean = true,
    val searchEngine: String = "google", // "google" | "duckduckgo" | "brave" | "bing"
    val verticalTabs: Boolean = false,
    val hideTabClose: Boolean = false,
    val middleClickClose: Boolean = true,
    val scrollableTabs: Boolean = false,
    val tabHoverMode: String = "card",
    val inactiveTabsDim: Boolean = true,
    val adblockEnabled: Boolean = true,
    val httpsUpgrade: Boolean = true,
    val stripTracking: Boolean = true,
    val clearOnExit: Boolean = false,
    val cookiesEnabled: Boolean = true,
    val thirdPartyCookiesBlockedInPrivate: Boolean = true,
    val trackersBlocked: Long = 0L,
    val onboardingCompleted: Boolean = false,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("profile_name", profileName)
        put("startup_mode", startupMode)
        put("startup_urls", startupUrls)
        put("newtab_shows", newtabShows)
        put("theme", theme)
        put("bookmarks_bar", bookmarksBar)
        put("show_tab_search", showTabSearch)
        put("show_home_button", showHomeButton)
        put("autocomplete", autocomplete)
        put("ac_history", acHistory)
        put("ac_bookmarks", acBookmarks)
        put("ac_quick_cmds", acQuickCmds)
        put("search_engine", searchEngine)
        put("vertical_tabs", verticalTabs)
        put("hide_tab_close", hideTabClose)
        put("middle_click_close", middleClickClose)
        put("scrollable_tabs", scrollableTabs)
        put("tab_hover_mode", tabHoverMode)
        put("inactive_tabs_dim", inactiveTabsDim)
        put("adblock_enabled", adblockEnabled)
        put("https_upgrade", httpsUpgrade)
        put("strip_tracking", stripTracking)
        put("clear_on_exit", clearOnExit)
        put("cookies_enabled", cookiesEnabled)
        put("third_party_cookies_blocked_in_private", thirdPartyCookiesBlockedInPrivate)
        put("trackers_blocked", trackersBlocked)
        put("onboarding_completed", onboardingCompleted)
    }

    companion object {
        private val VALID_ENGINES = setOf("google", "duckduckgo", "brave", "bing")
        private val VALID_THEMES = setOf("dark", "midnight", "light")
        private val VALID_STARTUP = setOf("newtab", "continue", "custom")

        fun fromJson(obj: JSONObject?, fallback: AppSettings = AppSettings()): AppSettings {
            if (obj == null) return fallback
            val rawEngine = obj.optString("search_engine", fallback.searchEngine).lowercase()
            val rawTheme = obj.optString("theme", fallback.theme).lowercase()
            val rawStartup = obj.optString("startup_mode", fallback.startupMode).lowercase()
            return AppSettings(
                profileName = obj.optString("profile_name", fallback.profileName).take(64).ifBlank { "Person 1" },
                startupMode = if (rawStartup in VALID_STARTUP) rawStartup else fallback.startupMode,
                startupUrls = obj.optString("startup_urls", fallback.startupUrls).take(1024),
                newtabShows = if (obj.optString("newtab_shows", fallback.newtabShows) == "blank") "blank" else "dashboard",
                theme = if (rawTheme in VALID_THEMES) rawTheme else fallback.theme,
                bookmarksBar = obj.optString("bookmarks_bar", fallback.bookmarksBar),
                showTabSearch = obj.optBoolean("show_tab_search", fallback.showTabSearch),
                showHomeButton = obj.optBoolean("show_home_button", fallback.showHomeButton),
                autocomplete = obj.optBoolean("autocomplete", fallback.autocomplete),
                acHistory = obj.optBoolean("ac_history", fallback.acHistory),
                acBookmarks = obj.optBoolean("ac_bookmarks", fallback.acBookmarks),
                acQuickCmds = obj.optBoolean("ac_quick_cmds", fallback.acQuickCmds),
                searchEngine = if (rawEngine in VALID_ENGINES) rawEngine else "google",
                verticalTabs = obj.optBoolean("vertical_tabs", fallback.verticalTabs),
                hideTabClose = obj.optBoolean("hide_tab_close", fallback.hideTabClose),
                middleClickClose = obj.optBoolean("middle_click_close", fallback.middleClickClose),
                scrollableTabs = obj.optBoolean("scrollable_tabs", fallback.scrollableTabs),
                tabHoverMode = obj.optString("tab_hover_mode", fallback.tabHoverMode),
                inactiveTabsDim = obj.optBoolean("inactive_tabs_dim", fallback.inactiveTabsDim),
                adblockEnabled = obj.optBoolean("adblock_enabled", fallback.adblockEnabled),
                httpsUpgrade = obj.optBoolean("https_upgrade", fallback.httpsUpgrade),
                stripTracking = obj.optBoolean("strip_tracking", fallback.stripTracking),
                clearOnExit = obj.optBoolean("clear_on_exit", fallback.clearOnExit),
                cookiesEnabled = obj.optBoolean("cookies_enabled", fallback.cookiesEnabled),
                thirdPartyCookiesBlockedInPrivate = obj.optBoolean(
                    "third_party_cookies_blocked_in_private",
                    fallback.thirdPartyCookiesBlockedInPrivate
                ),
                trackersBlocked = obj.optLong("trackers_blocked", fallback.trackersBlocked).coerceAtLeast(0L),
                onboardingCompleted = obj.optBoolean("onboarding_completed", fallback.onboardingCompleted),
            )
        }
    }
}

data class TabSnapshot(
    val id: Int,
    val title: String,
    val url: String,
    val isPrivate: Boolean,
    val isLoading: Boolean,
    val progress: Int,
    val canGoBack: Boolean,
    val canGoForward: Boolean,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("title", title)
        put("url", url)
        put("private", isPrivate)
        put("loading", isLoading)
        put("progress", progress)
        put("can_go_back", canGoBack)
        put("can_go_forward", canGoForward)
    }
}

data class BookmarkItem(
    val id: Long,
    val url: String,
    val title: String,
    val createdAt: Long = 0L,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("url", url)
        put("title", title)
        put("created_at", createdAt)
    }
}

data class HistoryItem(
    val id: Long,
    val url: String,
    val title: String,
    val visitedAt: Long,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("url", url)
        put("title", title)
        put("visited_at", visitedAt)
    }
}

data class DownloadRecord(
    val id: Long,
    val systemDownloadId: Long,
    val url: String,
    val fileName: String,
    val mimeType: String,
    val status: String, // "pending" | "running" | "completed" | "failed" | "missing"
    val bytesDownloaded: Long = 0L,
    val bytesTotal: Long = -1L,
    val errorReason: String? = null,
    val createdAt: Long,
    val fileExists: Boolean? = null,
    val canOpen: Boolean = false,
    val canRetry: Boolean = false,
    val requiresConfirmation: Boolean = false,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("system_download_id", systemDownloadId)
        put("url", url)
        put("file_name", fileName)
        put("mime_type", mimeType)
        put("status", status)
        put("bytes_downloaded", bytesDownloaded)
        put("bytes_total", bytesTotal)
        if (!errorReason.isNullOrBlank()) {
            put("error", errorReason)
        }
        put("created_at", createdAt)
        if (fileExists != null) {
            put("file_exists", fileExists)
        }
        put("can_open", canOpen)
        put("can_show_in_folder", false)
        put("can_retry", canRetry)
        put("requires_confirmation", requiresConfirmation)
    }
}

data class SuggestionItem(
    val kind: String, // "search" | "site" | "command" | "bookmark" | "history"
    val title: String,
    val subtitle: String,
    val value: String,
    val command: String? = null,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("kind", kind)
        put("title", title)
        put("subtitle", subtitle)
        put("value", value)
        if (!command.isNullOrEmpty()) {
            put("command", command)
        }
    }
}

data class BrowserStateSnapshot(
    val tabs: List<TabSnapshot>,
    val activeTabId: Int?,
    val url: String,
    val title: String,
    val isPrivate: Boolean,
    val isLoading: Boolean,
    val progress: Int,
    val canGoBack: Boolean,
    val canGoForward: Boolean,
    val bookmarked: Boolean,
    val bookmarks: List<BookmarkItem>,
    val settings: AppSettings,
    val versionName: String,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("platform", "android")
        put("version", versionName)
        put("tabs", JSONArray().apply { tabs.forEach { put(it.toJson()) } })
        put("active", activeTabId ?: JSONObject.NULL)
        put("url", url)
        put("title", title)
        put("private", isPrivate)
        put("loading", isLoading)
        put("progress", progress)
        put("can_go_back", canGoBack)
        put("can_go_forward", canGoForward)
        put("zoom", 100)
        put("bookmarked", bookmarked)
        put("bookmarks", JSONArray().apply { bookmarks.forEach { put(it.toJson()) } })
        put("show_bookmarks_bar", false)
        put("menu_open", false)
        put("maximized", false)
        put("settings", settings.toJson())
    }
}
