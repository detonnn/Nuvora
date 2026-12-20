package com.nuvora.browser.pulse

import org.json.JSONObject

enum class PulseCategory(val key: String, val channelId: String) {
    NEWS("news", "nuvora_pulse_news"),
    UPDATES("updates", "nuvora_pulse_updates"),
    TIPS("tips", "nuvora_pulse_tips"),
    ANNOUNCEMENTS("announcements", "nuvora_pulse_announcements");

    companion object {
        fun fromKey(key: String): PulseCategory? =
            entries.firstOrNull { it.key == key.trim().lowercase() }
    }
}

data class PulseItem(
    val id: String,
    val category: PulseCategory,
    val title: String,
    val body: String,
    val publishedAt: Long, // epoch seconds
    val url: String? = null,
)

data class PulseTestResult(
    val ok: Boolean,
    val error: String? = null,
)

data class PulseSettings(
    val enabled: Boolean = false,
    val newsEnabled: Boolean = true,
    val updatesEnabled: Boolean = true,
    val tipsEnabled: Boolean = true,
    val announcementsEnabled: Boolean = true,
    val frequencyHours: Int = DEFAULT_FREQUENCY_HOURS,
    val quietHoursEnabled: Boolean = false,
    val quietStartMinutes: Int = DEFAULT_QUIET_START_MINUTES,
    val quietEndMinutes: Int = DEFAULT_QUIET_END_MINUTES,
    val dailyLimit: Int = DEFAULT_DAILY_LIMIT,
) {
    val anyCategoryEnabled: Boolean
        get() = newsEnabled || updatesEnabled || tipsEnabled || announcementsEnabled

    fun isCategoryEnabled(category: PulseCategory): Boolean = when (category) {
        PulseCategory.NEWS -> newsEnabled
        PulseCategory.UPDATES -> updatesEnabled
        PulseCategory.TIPS -> tipsEnabled
        PulseCategory.ANNOUNCEMENTS -> announcementsEnabled
    }

    fun toJson(): JSONObject = JSONObject().apply {
        put("enabled", enabled)
        put("news_enabled", newsEnabled)
        put("updates_enabled", updatesEnabled)
        put("tips_enabled", tipsEnabled)
        put("announcements_enabled", announcementsEnabled)
        put("frequency_hours", frequencyHours)
        put("quiet_hours_enabled", quietHoursEnabled)
        put("quiet_start_minutes", quietStartMinutes)
        put("quiet_end_minutes", quietEndMinutes)
        put("daily_limit", dailyLimit)
    }

    companion object {
        val ALLOWED_FREQUENCIES = listOf(0, 1, 3, 6, 12, 24)
        const val DEFAULT_FREQUENCY_HOURS = 6
        const val DEFAULT_QUIET_START_MINUTES = 22 * 60
        const val DEFAULT_QUIET_END_MINUTES = 7 * 60
        const val DEFAULT_DAILY_LIMIT = 3
        const val MIN_DAILY_LIMIT = 1
        const val MAX_DAILY_LIMIT = 20

        fun fromJson(obj: JSONObject?, fallback: PulseSettings = PulseSettings()): PulseSettings {
            if (obj == null) return fallback
            val rawFreq = obj.optInt("frequency_hours", fallback.frequencyHours)
            val freq = if (rawFreq in ALLOWED_FREQUENCIES) rawFreq else fallback.frequencyHours
            val start = obj.optInt("quiet_start_minutes", fallback.quietStartMinutes)
                .let { if (it in 0..1439) it else fallback.quietStartMinutes }
            val end = obj.optInt("quiet_end_minutes", fallback.quietEndMinutes)
                .let { if (it in 0..1439) it else fallback.quietEndMinutes }
            val limit = obj.optInt("daily_limit", fallback.dailyLimit)
                .coerceIn(MIN_DAILY_LIMIT, MAX_DAILY_LIMIT)
            return PulseSettings(
                enabled = obj.optBoolean("enabled", fallback.enabled),
                newsEnabled = obj.optBoolean("news_enabled", fallback.newsEnabled),
                updatesEnabled = obj.optBoolean("updates_enabled", fallback.updatesEnabled),
                tipsEnabled = obj.optBoolean("tips_enabled", fallback.tipsEnabled),
                announcementsEnabled = obj.optBoolean("announcements_enabled", fallback.announcementsEnabled),
                frequencyHours = freq,
                quietHoursEnabled = obj.optBoolean("quiet_hours_enabled", fallback.quietHoursEnabled),
                quietStartMinutes = start,
                quietEndMinutes = end,
                dailyLimit = limit,
            )
        }
    }
}

enum class PulsePermissionStatus(val key: String) {
    GRANTED("granted"),
    NOT_REQUESTED("not_requested"),
    DENIED("denied"),
    BLOCKED("blocked"),
}

object PulseIntents {
    const val EXTRA_TARGET_URL = "com.nuvora.browser.extra.PULSE_TARGET_URL"
}
