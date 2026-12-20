package com.nuvora.browser.pulse

import java.util.TimeZone

sealed class PulseSourceResult {
    data class Parsed(val items: List<PulseItem>) : PulseSourceResult()
    object NotConfigured : PulseSourceResult()
    object Failed : PulseSourceResult()
}

interface PulseSource {
    fun fetchFeed(): PulseSourceResult
    fun fetchLatestRelease(installedVersion: String, nowEpochSeconds: Long): PulseSourceResult
}

interface PulseSettingsStore {
    fun loadSettings(): PulseSettings
    fun loadDeliveredIds(): Set<String>
    fun getDailyCount(epochDay: Long): Int
    fun recordDelivered(id: String, epochDay: Long)
}

interface PulseNotificationSink {
    fun hasPermission(): Boolean
    fun isChannelEnabled(category: PulseCategory): Boolean
    fun post(item: PulseItem): Boolean
}

enum class PulseSyncOutcome { SUCCESS, RETRY }

data class PulseSyncResult(
    val outcome: PulseSyncOutcome,
    val delivered: Int,
)

class PulseSyncEngine(
    private val source: PulseSource,
    private val store: PulseSettingsStore,
    private val sink: PulseNotificationSink,
    private val installedVersion: String,
) {
    fun sync(
        nowMillis: Long,
        timeZone: TimeZone = TimeZone.getDefault(),
    ): PulseSyncResult {
        val settings = store.loadSettings()
        if (
            !settings.enabled ||
                settings.frequencyHours <= 0 ||
                !settings.anyCategoryEnabled ||
                !sink.hasPermission()
        ) {
            return PulseSyncResult(PulseSyncOutcome.SUCCESS, 0)
        }

        val feedResult = source.fetchFeed()
        val releaseResult = source.fetchLatestRelease(installedVersion, nowMillis / 1000L)
        val attempted =
            feedResult !is PulseSourceResult.NotConfigured ||
                releaseResult !is PulseSourceResult.NotConfigured
        val usable =
            feedResult is PulseSourceResult.Parsed ||
                releaseResult is PulseSourceResult.Parsed
        if (attempted && !usable) {
            return PulseSyncResult(PulseSyncOutcome.RETRY, 0)
        }
        if (!usable) return PulseSyncResult(PulseSyncOutcome.SUCCESS, 0)

        if (PulsePolicy.isQuietAt(nowMillis, timeZone, settings)) {
            return PulseSyncResult(PulseSyncOutcome.SUCCESS, 0)
        }

        val deliveredIds = store.loadDeliveredIds()
        val combined = LinkedHashMap<String, PulseItem>()
        for (result in listOf(feedResult, releaseResult)) {
            if (result is PulseSourceResult.Parsed) {
                for (item in result.items) {
                    if (!combined.containsKey(item.id)) combined[item.id] = item
                }
            }
        }

        val epochDay = PulsePolicy.epochDay(nowMillis, timeZone)
        val remainingToday = (settings.dailyLimit - store.getDailyCount(epochDay)).coerceAtLeast(0)
        val batchLimit = minOf(remainingToday, PulsePolicy.MAX_PER_SYNC)
        if (batchLimit <= 0) return PulseSyncResult(PulseSyncOutcome.SUCCESS, 0)

        val candidates = combined.values
            .asSequence()
            .filter { settings.isCategoryEnabled(it.category) }
            .filter { it.id !in deliveredIds }
            .filter { sink.isChannelEnabled(it.category) }
            .sortedWith(compareByDescending<PulseItem> { it.publishedAt }.thenBy { it.id })
            .take(batchLimit)
            .toList()

        var delivered = 0
        for (item in candidates) {
            if (sink.post(item)) {
                store.recordDelivered(item.id, epochDay)
                delivered++
            }
        }
        return PulseSyncResult(PulseSyncOutcome.SUCCESS, delivered)
    }
}
