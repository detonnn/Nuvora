package com.nuvora.browser.pulse

import java.net.URI
import java.time.Instant
import java.util.Calendar
import java.util.TimeZone

object PulsePolicy {
    const val MAX_PER_SYNC = 3
    const val MAX_TITLE_LENGTH = 120
    const val MAX_BODY_LENGTH = 500
    const val MAX_ID_LENGTH = 64
    const val MAX_URL_LENGTH = 2048
    const val MAX_FEED_ITEMS = 100
    const val MAX_RESPONSE_BYTES = 256 * 1024
    const val MAX_DELIVERED_IDS = 500
    const val MIN_PUBLISHED_AT = 1_577_836_800L // 2020-01-01T00:00:00Z
    const val MAX_PUBLISHED_AT = 4_102_444_800L // 2100-01-01T00:00:00Z
    const val API_TIRAMISU = 33

    const val NOTIFICATION_ID_BASE = 0x20000000
    const val SUMMARY_NOTIFICATION_ID = 0x4E560001
    const val TEST_NOTIFICATION_ID = 0x4E560002

    private val ID_REGEX = Regex("^[A-Za-z0-9._-]{1,$MAX_ID_LENGTH}$")
    private val WHITESPACE_REGEX = Regex("\\s+")

    fun isValidContentId(id: String): Boolean = ID_REGEX.matches(id)

    fun cleanText(raw: String): String {
        val filtered = buildString {
            for (ch in raw) {
                if (ch.isISOControl()) {
                    if (ch == '\n' || ch == '\r' || ch == '\t') append(' ')
                } else {
                    append(ch)
                }
            }
        }
        return filtered.replace(WHITESPACE_REGEX, " ").trim()
    }

    fun isSafeHttpsUrl(raw: String): Boolean {
        val s = raw.trim()
        if (s.length !in 9..MAX_URL_LENGTH) return false
        if (!s.startsWith("https://", ignoreCase = true)) return false
        if (s.any { it.isWhitespace() || it.isISOControl() }) return false
        return try {
            val uri = URI(s)
            uri.scheme.equals("https", ignoreCase = true) &&
                !uri.host.isNullOrBlank() &&
                uri.userInfo == null
        } catch (_: Exception) {
            false
        }
    }

    fun isQuietAt(nowMillis: Long, timeZone: TimeZone, settings: PulseSettings): Boolean {
        if (!settings.quietHoursEnabled) return false
        val start = settings.quietStartMinutes
        val end = settings.quietEndMinutes
        if (start == end) return false
        val calendar = Calendar.getInstance(timeZone).apply { timeInMillis = nowMillis }
        val minutes = calendar.get(Calendar.HOUR_OF_DAY) * 60 + calendar.get(Calendar.MINUTE)
        return if (start < end) {
            minutes in start until end
        } else {
            minutes >= start || minutes < end
        }
    }

    fun initialDelayUntilActiveMillis(
        nowMillis: Long,
        timeZone: TimeZone,
        settings: PulseSettings,
    ): Long {
        if (!isQuietAt(nowMillis, timeZone, settings)) return 0L
        val calendar = Calendar.getInstance(timeZone).apply { timeInMillis = nowMillis }
        val nowMinutes = calendar.get(Calendar.HOUR_OF_DAY) * 60 + calendar.get(Calendar.MINUTE)
        var deltaMinutes = settings.quietEndMinutes - nowMinutes
        if (deltaMinutes <= 0) deltaMinutes += 24 * 60
        val msIntoMinute =
            calendar.get(Calendar.SECOND) * 1000L + calendar.get(Calendar.MILLISECOND)
        return (deltaMinutes * 60_000L - msIntoMinute).coerceAtLeast(60_000L)
    }

    fun epochDay(nowMillis: Long, timeZone: TimeZone): Long =
        Instant.ofEpochMilli(nowMillis).atZone(timeZone.toZoneId()).toLocalDate().toEpochDay()

    fun notificationIdFor(contentId: String): Int =
        NOTIFICATION_ID_BASE or (contentId.hashCode() and 0x1FFFFFFF)
}

object PulsePermissionPolicy {
    fun status(
        apiLevel: Int,
        runtimeGranted: Boolean,
        appNotificationsEnabled: Boolean,
        permissionRequested: Boolean,
    ): PulsePermissionStatus {
        if (apiLevel >= PulsePolicy.API_TIRAMISU && !runtimeGranted) {
            return if (permissionRequested) {
                PulsePermissionStatus.DENIED
            } else {
                PulsePermissionStatus.NOT_REQUESTED
            }
        }
        if (!appNotificationsEnabled) return PulsePermissionStatus.BLOCKED
        return PulsePermissionStatus.GRANTED
    }

    fun shouldRequestPermission(
        apiLevel: Int,
        runtimeGranted: Boolean,
        permissionRequested: Boolean,
    ): Boolean =
        apiLevel >= PulsePolicy.API_TIRAMISU &&
            !runtimeGranted &&
            !permissionRequested
}

data class PulseScheduleSpec(
    val intervalHours: Int,
    val requiresNetwork: Boolean = true,
    val requiresBatteryNotLow: Boolean = true,
    val backoffSeconds: Long = 30L,
)

object PulseSchedulingPolicy {
    const val MIN_INTERVAL_MINUTES = 15

    fun specFor(settings: PulseSettings, permissionGranted: Boolean): PulseScheduleSpec? {
        if (!settings.enabled || !permissionGranted || !settings.anyCategoryEnabled) return null
        val hours = settings.frequencyHours
        if (hours !in PulseSettings.ALLOWED_FREQUENCIES || hours <= 0) return null
        // Every allowed frequency is at least 1 hour, above WorkManager's 15-minute floor.
        return PulseScheduleSpec(intervalHours = hours)
    }
}
