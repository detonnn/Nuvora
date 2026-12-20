package com.nuvora.browser.pulse

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject

class PulsePrefs(context: Context) : PulseSettingsStore {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    @Synchronized
    override fun loadSettings(): PulseSettings {
        val raw = prefs.getString(KEY_SETTINGS, null) ?: return PulseSettings()
        return try {
            PulseSettings.fromJson(JSONObject(raw))
        } catch (_: Exception) {
            PulseSettings()
        }
    }

    @Synchronized
    fun saveSettings(settings: PulseSettings) {
        prefs.edit().putString(KEY_SETTINGS, settings.toJson().toString()).apply()
    }

    @Synchronized
    override fun loadDeliveredIds(): Set<String> {
        val raw = prefs.getString(KEY_DELIVERED, null) ?: return emptySet()
        return try {
            val arr = JSONArray(raw)
            val out = LinkedHashSet<String>()
            for (i in 0 until arr.length()) {
                val id = arr.optString(i, "").trim()
                if (id.isNotEmpty()) out.add(id)
            }
            out
        } catch (_: Exception) {
            emptySet()
        }
    }

    @Synchronized
    override fun getDailyCount(epochDay: Long): Int {
        if (prefs.getLong(KEY_DAY, Long.MIN_VALUE) != epochDay) return 0
        return prefs.getInt(KEY_COUNT, 0).coerceAtLeast(0)
    }

    @Synchronized
    override fun recordDelivered(id: String, epochDay: Long) {
        val ids = loadDeliveredIds().toMutableList()
        ids.remove(id)
        ids.add(id)
        while (ids.size > PulsePolicy.MAX_DELIVERED_IDS) ids.removeAt(0)
        val arr = JSONArray().apply { ids.forEach { put(it) } }
        val currentDay = prefs.getLong(KEY_DAY, Long.MIN_VALUE)
        val newCount = if (currentDay == epochDay) prefs.getInt(KEY_COUNT, 0) + 1 else 1
        prefs.edit()
            .putString(KEY_DELIVERED, arr.toString())
            .putLong(KEY_DAY, epochDay)
            .putInt(KEY_COUNT, newCount)
            .apply()
    }

    @Synchronized
    fun wasPermissionRequested(): Boolean = prefs.getBoolean(KEY_PERMISSION_REQUESTED, false)

    @Synchronized
    fun markPermissionRequested() {
        prefs.edit().putBoolean(KEY_PERMISSION_REQUESTED, true).apply()
    }

    companion object {
        private const val PREFS_NAME = "nuvora_pulse"
        private const val KEY_SETTINGS = "settings_v1"
        private const val KEY_DELIVERED = "delivered_ids_v1"
        private const val KEY_DAY = "daily_day"
        private const val KEY_COUNT = "daily_count"
        private const val KEY_PERMISSION_REQUESTED = "permission_requested"
    }
}
