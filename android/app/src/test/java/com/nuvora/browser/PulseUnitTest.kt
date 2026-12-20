package com.nuvora.browser

import com.nuvora.browser.pulse.PulseCategory
import com.nuvora.browser.pulse.PulseFeedParser
import com.nuvora.browser.pulse.PulseItem
import com.nuvora.browser.pulse.PulseNotificationSink
import com.nuvora.browser.pulse.PulsePermissionPolicy
import com.nuvora.browser.pulse.PulsePermissionStatus
import com.nuvora.browser.pulse.PulsePolicy
import com.nuvora.browser.pulse.PulseReleaseResult
import com.nuvora.browser.pulse.PulseScheduleSpec
import com.nuvora.browser.pulse.PulseSchedulingPolicy
import com.nuvora.browser.pulse.PulseSettings
import com.nuvora.browser.pulse.PulseSettingsStore
import com.nuvora.browser.pulse.PulseSource
import com.nuvora.browser.pulse.PulseSourceResult
import com.nuvora.browser.pulse.PulseSyncEngine
import com.nuvora.browser.pulse.PulseSyncOutcome
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.util.TimeZone

class PulseUnitTest {

    private class FakeStore(
        var settings: PulseSettings = PulseSettings(enabled = true, frequencyHours = 6),
        val delivered: MutableSet<String> = LinkedHashSet(),
        val dailyCounts: MutableMap<Long, Int> = HashMap(),
    ) : PulseSettingsStore {
        override fun loadSettings(): PulseSettings = settings
        override fun loadDeliveredIds(): Set<String> = delivered.toSet()
        override fun getDailyCount(epochDay: Long): Int = dailyCounts[epochDay] ?: 0
        override fun recordDelivered(id: String, epochDay: Long) {
            delivered.add(id)
            dailyCounts[epochDay] = (dailyCounts[epochDay] ?: 0) + 1
        }
    }

    private class FakeSource(
        var feed: PulseSourceResult = PulseSourceResult.Parsed(emptyList()),
        var release: PulseSourceResult = PulseSourceResult.Parsed(emptyList()),
    ) : PulseSource {
        var feedCalls = 0
        var releaseCalls = 0
        override fun fetchFeed(): PulseSourceResult {
            feedCalls++
            return feed
        }

        override fun fetchLatestRelease(
            installedVersion: String,
            nowEpochSeconds: Long,
        ): PulseSourceResult {
            releaseCalls++
            return release
        }
    }

    private class FakeSink(
        var permission: Boolean = true,
        var blocked: Set<PulseCategory> = emptySet(),
    ) : PulseNotificationSink {
        val posted = ArrayList<PulseItem>()
        override fun hasPermission(): Boolean = permission
        override fun isChannelEnabled(category: PulseCategory): Boolean = category !in blocked
        override fun post(item: PulseItem): Boolean {
            posted.add(item)
            return true
        }
    }

    private fun utcMillis(hour: Int, minute: Int): Long =
        ZonedDateTime.of(2026, 1, 15, hour, minute, 0, 0, ZoneOffset.UTC)
            .toInstant()
            .toEpochMilli()

    private fun item(
        id: String,
        category: PulseCategory = PulseCategory.TIPS,
        publishedAt: Long = 1_700_000_000L,
    ) = PulseItem(
        id = id,
        category = category,
        title = "Title $id",
        body = "Body $id",
        publishedAt = publishedAt,
        url = null,
    )

    @Test
    fun defaults_require_explicit_opt_in_and_validate_frequency_preferences() {
        val defaults = PulseSettings()
        assertFalse(defaults.enabled)
        assertTrue(defaults.newsEnabled)
        assertTrue(defaults.updatesEnabled)
        assertTrue(defaults.tipsEnabled)
        assertTrue(defaults.announcementsEnabled)
        assertEquals(6, defaults.frequencyHours)
        assertEquals(listOf(0, 1, 3, 6, 12, 24), PulseSettings.ALLOWED_FREQUENCIES)

        for (hours in listOf(0, 1, 3, 6, 12, 24)) {
            val parsed = PulseSettings.fromJson(
                JSONObject().put("enabled", true).put("frequency_hours", hours)
            )
            assertTrue(parsed.enabled)
            assertEquals(hours, parsed.frequencyHours)
        }

        val invalid = PulseSettings.fromJson(
            JSONObject()
                .put("frequency_hours", 5)
                .put("daily_limit", 999)
                .put("quiet_start_minutes", -1)
                .put("quiet_end_minutes", 5000)
        )
        assertEquals(6, invalid.frequencyHours)
        assertEquals(PulseSettings.MAX_DAILY_LIMIT, invalid.dailyLimit)
        assertEquals(PulseSettings.DEFAULT_QUIET_START_MINUTES, invalid.quietStartMinutes)
        assertEquals(PulseSettings.DEFAULT_QUIET_END_MINUTES, invalid.quietEndMinutes)

        val roundTrip = defaults.copy(
            enabled = true,
            newsEnabled = false,
            frequencyHours = 12,
            quietHoursEnabled = true,
            quietStartMinutes = 23 * 60,
            quietEndMinutes = 6 * 60,
            dailyLimit = 5,
        )
        assertEquals(roundTrip, PulseSettings.fromJson(roundTrip.toJson()))
    }

    @Test
    fun scheduling_and_cancellation_policy_respect_opt_in_permission_and_intervals() {
        val defaults = PulseSettings()
        assertNull(PulseSchedulingPolicy.specFor(defaults, permissionGranted = true))
        assertNull(PulseSchedulingPolicy.specFor(defaults, permissionGranted = false))

        val enabled = defaults.copy(enabled = true, frequencyHours = 6)
        assertNull(PulseSchedulingPolicy.specFor(enabled, permissionGranted = false))
        val spec = PulseSchedulingPolicy.specFor(enabled, permissionGranted = true)
        assertNotNull(spec)
        assertEquals(6, spec!!.intervalHours)
        assertTrue(spec.requiresNetwork)
        assertTrue(spec.requiresBatteryNotLow)
        assertTrue(spec.backoffSeconds >= 10L)

        assertNull(
            PulseSchedulingPolicy.specFor(
                enabled.copy(frequencyHours = 0),
                permissionGranted = true,
            )
        )
        assertNull(
            PulseSchedulingPolicy.specFor(
                enabled.copy(
                    newsEnabled = false,
                    updatesEnabled = false,
                    tipsEnabled = false,
                    announcementsEnabled = false,
                ),
                permissionGranted = true,
            )
        )
        assertNotNull(
            PulseSchedulingPolicy.specFor(
                enabled.copy(newsEnabled = false),
                permissionGranted = true,
            )
        )

        for (hours in listOf(1, 3, 6, 12, 24)) {
            val result = PulseSchedulingPolicy.specFor(
                enabled.copy(frequencyHours = hours),
                permissionGranted = true,
            )
            assertNotNull(result)
            assertEquals(hours, result!!.intervalHours)
            assertTrue(result.intervalHours * 60 >= PulseSchedulingPolicy.MIN_INTERVAL_MINUTES)
        }
    }

    @Test
    fun permission_policy_handles_android13_request_once_and_system_block() {
        assertEquals(
            PulsePermissionStatus.NOT_REQUESTED,
            PulsePermissionPolicy.status(33, runtimeGranted = false, appNotificationsEnabled = false, permissionRequested = false)
        )
        assertEquals(
            PulsePermissionStatus.DENIED,
            PulsePermissionPolicy.status(33, runtimeGranted = false, appNotificationsEnabled = false, permissionRequested = true)
        )
        assertEquals(
            PulsePermissionStatus.BLOCKED,
            PulsePermissionPolicy.status(33, runtimeGranted = true, appNotificationsEnabled = false, permissionRequested = true)
        )
        assertEquals(
            PulsePermissionStatus.GRANTED,
            PulsePermissionPolicy.status(33, runtimeGranted = true, appNotificationsEnabled = true, permissionRequested = true)
        )
        assertEquals(
            PulsePermissionStatus.GRANTED,
            PulsePermissionPolicy.status(30, runtimeGranted = true, appNotificationsEnabled = true, permissionRequested = false)
        )
        assertEquals(
            PulsePermissionStatus.BLOCKED,
            PulsePermissionPolicy.status(30, runtimeGranted = true, appNotificationsEnabled = false, permissionRequested = false)
        )

        assertTrue(
            PulsePermissionPolicy.shouldRequestPermission(33, runtimeGranted = false, permissionRequested = false)
        )
        assertFalse(
            PulsePermissionPolicy.shouldRequestPermission(33, runtimeGranted = false, permissionRequested = true)
        )
        assertFalse(
            PulsePermissionPolicy.shouldRequestPermission(33, runtimeGranted = true, permissionRequested = false)
        )
        assertFalse(
            PulsePermissionPolicy.shouldRequestPermission(32, runtimeGranted = false, permissionRequested = false)
        )
    }

    @Test
    fun quiet_hours_suppress_delivery_and_compute_initial_delay() {
        val tz = TimeZone.getTimeZone("UTC")
        val quiet = PulseSettings(
            quietHoursEnabled = true,
            quietStartMinutes = 22 * 60,
            quietEndMinutes = 7 * 60,
        )
        assertTrue(PulsePolicy.isQuietAt(utcMillis(23, 0), tz, quiet))
        assertTrue(PulsePolicy.isQuietAt(utcMillis(6, 59), tz, quiet))
        assertFalse(PulsePolicy.isQuietAt(utcMillis(7, 0), tz, quiet))
        assertFalse(PulsePolicy.isQuietAt(utcMillis(12, 0), tz, quiet))
        assertFalse(PulsePolicy.isQuietAt(utcMillis(21, 59), tz, quiet))

        val sameDay = quiet.copy(quietStartMinutes = 12 * 60, quietEndMinutes = 14 * 60)
        assertTrue(PulsePolicy.isQuietAt(utcMillis(13, 0), tz, sameDay))
        assertFalse(PulsePolicy.isQuietAt(utcMillis(11, 59), tz, sameDay))
        assertFalse(PulsePolicy.isQuietAt(utcMillis(14, 0), tz, sameDay))

        assertFalse(PulsePolicy.isQuietAt(utcMillis(23, 0), tz, quiet.copy(quietHoursEnabled = false)))
        assertFalse(
            PulsePolicy.isQuietAt(
                utcMillis(23, 0),
                tz,
                quiet.copy(quietStartMinutes = 60, quietEndMinutes = 60),
            )
        )

        assertEquals(
            27_000_000L,
            PulsePolicy.initialDelayUntilActiveMillis(utcMillis(23, 30), tz, quiet)
        )
        assertEquals(0L, PulsePolicy.initialDelayUntilActiveMillis(utcMillis(12, 0), tz, quiet))

        val store = FakeStore(settings = quiet.copy(enabled = true, frequencyHours = 6))
        val sink = FakeSink()
        val source = FakeSource(feed = PulseSourceResult.Parsed(listOf(item("tip-1"))))
        val engine = PulseSyncEngine(source, store, sink, "1.2.1")
        val result = engine.sync(utcMillis(23, 0), tz)
        assertEquals(PulseSyncOutcome.SUCCESS, result.outcome)
        assertEquals(0, result.delivered)
        assertTrue(sink.posted.isEmpty())

        val afterQuiet = engine.sync(utcMillis(8, 0), tz)
        assertEquals(1, afterQuiet.delivered)
    }

    @Test
    fun feed_validation_accepts_valid_items_and_rejects_bad_schema_or_content() {
        val items = JSONArray()
            .put(
                JSONObject()
                    .put("id", "tip-valid")
                    .put("category", "tips")
                    .put("title", "Valid tip")
                    .put("body", "A useful tip.")
                    .put("published_at", 1_700_000_000L)
            )
            .put(
                JSONObject()
                    .put("id", "news-valid")
                    .put("category", "news")
                    .put("title", "Valid news")
                    .put("body", "Some news.")
                    .put("published_at", 1_700_000_001L)
                    .put("url", "https://example.com/news")
            )
            .put(
                JSONObject()
                    .put("id", "bad-category")
                    .put("category", "unknown")
                    .put("title", "Bad")
                    .put("body", "Bad")
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "bad-http-url")
                    .put("category", "tips")
                    .put("title", "Bad URL")
                    .put("body", "Bad URL")
                    .put("published_at", 1L)
                    .put("url", "http://example.com")
            )
            .put(
                JSONObject()
                    .put("id", "bad-scheme-url")
                    .put("category", "tips")
                    .put("title", "Bad URL")
                    .put("body", "Bad URL")
                    .put("published_at", 1L)
                    .put("url", "javascript:alert(1)")
            )
            .put(
                JSONObject()
                    .put("id", "too-long-title")
                    .put("category", "tips")
                    .put("title", "x".repeat(PulsePolicy.MAX_TITLE_LENGTH + 1))
                    .put("body", "Body")
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "too-long-body")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("body", "x".repeat(PulsePolicy.MAX_BODY_LENGTH + 1))
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "bad id!")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("body", "Body")
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "missing-body")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "bad-timestamp")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("body", "Body")
                    .put("published_at", 0L)
            )
            .put(
                JSONObject()
                    .put("id", "ancient-timestamp")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("body", "Body")
                    .put("published_at", 1L)
            )
            .put(
                JSONObject()
                    .put("id", "future-timestamp")
                    .put("category", "tips")
                    .put("title", "Title")
                    .put("body", "Body")
                    .put("published_at", 9_999_999_999L)
            )

        val raw = JSONObject().put("schema", 1).put("items", items).toString()
        val parsed = PulseFeedParser.parseFeed(raw)
        assertNotNull(parsed)
        assertEquals(2, parsed!!.size)
        assertEquals("tip-valid", parsed[0].id)
        assertEquals(PulseCategory.TIPS, parsed[0].category)
        assertEquals("https://example.com/news", parsed[1].url)

        assertNull(PulseFeedParser.parseFeed("not json"))
        assertNull(PulseFeedParser.parseFeed("""{"schema":2,"items":[]}"""))
        assertNull(PulseFeedParser.parseFeed("""{"schema":1}"""))
        assertNull(
            PulseFeedParser.parseFeed(
                JSONObject()
                    .put("schema", 1)
                    .put("items", JSONArray().apply { repeat(PulsePolicy.MAX_FEED_ITEMS + 1) { put(JSONObject()) } })
                    .toString()
            )
        )
    }

    @Test
    fun release_version_comparison_only_notifies_for_newer_stable_versions() {
        assertEquals(0, PulseFeedParser.compareVersions("v1.2.1", "1.2.1"))
        assertTrue(PulseFeedParser.compareVersions("v1.3.0", "1.2.1")!! > 0)
        assertTrue(PulseFeedParser.compareVersions("1.10.0", "1.9.9")!! > 0)
        assertTrue(PulseFeedParser.compareVersions("2.0.0", "1.99.99")!! > 0)
        assertTrue(PulseFeedParser.compareVersions("1.2.0", "1.2.1")!! < 0)
        assertTrue(PulseFeedParser.compareVersions("1.2.1-beta.1", "1.2.1")!! < 0)
        assertTrue(PulseFeedParser.compareVersions("1.2.1", "1.2.1-beta.1")!! > 0)
        assertTrue(PulseFeedParser.compareVersions("1.2.1-beta.2", "1.2.1-beta.1")!! > 0)
        assertNull(PulseFeedParser.compareVersions("not-a-version", "1.2.1"))

        val releaseJson = JSONObject()
            .put("tag_name", "v1.3.0")
            .put("html_url", "https://github.com/detonnn/Nuvora/releases/tag/v1.3.0")
            .put("name", "Nuvora 1.3.0")
            .put("body", "New features and fixes")
            .put("published_at", "2026-12-01T00:00:00Z")
            .put("draft", false)
            .put("prerelease", false)
            .toString()

        val update = PulseFeedParser.parseLatestRelease(releaseJson, "1.2.1", 1L)
        assertTrue(update is PulseReleaseResult.Update)
        val item = (update as PulseReleaseResult.Update).item
        assertEquals("release:v1.3.0", item.id)
        assertEquals(PulseCategory.UPDATES, item.category)
        assertEquals("https://github.com/detonnn/Nuvora/releases/tag/v1.3.0", item.url)
        assertTrue(item.body.contains("New features"))

        assertTrue(
            PulseFeedParser.parseLatestRelease(releaseJson, "1.3.0", 1L) is PulseReleaseResult.NoUpdate
        )
        assertTrue(
            PulseFeedParser.parseLatestRelease(
                releaseJson.replace("v1.3.0", "v1.2.0"),
                "1.2.1",
                1L,
            ) is PulseReleaseResult.NoUpdate
        )
        assertTrue(
            PulseFeedParser.parseLatestRelease(
                releaseJson.replace("\"prerelease\":false", "\"prerelease\":true"),
                "1.2.1",
                1L,
            ) is PulseReleaseResult.NoUpdate
        )
        // A prerelease tag must not notify even when GitHub's prerelease flag is false.
        assertTrue(
            PulseFeedParser.parseLatestRelease(
                releaseJson
                    .replace("v1.3.0", "v1.3.0-beta.1")
                    .replace("tag/v1.3.0", "tag/v1.3.0-beta.1"),
                "1.2.1",
                1L,
            ) is PulseReleaseResult.NoUpdate
        )
        assertTrue(
            PulseFeedParser.parseLatestRelease(
                releaseJson.replace("\"draft\":false", "\"draft\":true"),
                "1.2.1",
                1L,
            ) is PulseReleaseResult.NoUpdate
        )
        assertTrue(
            PulseFeedParser.parseLatestRelease(
                releaseJson.replace(
                    "https://github.com/detonnn/Nuvora/releases/tag/v1.3.0",
                    "http://example.com/release"
                ),
                "1.2.1",
                1L,
            ) is PulseReleaseResult.Invalid
        )
        assertTrue(PulseFeedParser.parseLatestRelease("not json", "1.2.1", 1L) is PulseReleaseResult.Invalid)
    }

    @Test
    fun duplicate_notifications_are_prevented_and_categories_are_filtered() {
        val now = utcMillis(12, 0)
        val tz = TimeZone.getTimeZone("UTC")
        val news = item("news-1", PulseCategory.NEWS, 100L)
        val tip = item("tip-1", PulseCategory.TIPS, 200L)
        val store = FakeStore(
            settings = PulseSettings(enabled = true, frequencyHours = 6, dailyLimit = 10)
        )
        val sink = FakeSink()
        val source = FakeSource(feed = PulseSourceResult.Parsed(listOf(news, tip)))
        val engine = PulseSyncEngine(source, store, sink, "1.2.1")

        val first = engine.sync(now, tz)
        assertEquals(PulseSyncOutcome.SUCCESS, first.outcome)
        assertEquals(2, first.delivered)
        assertEquals(setOf("news-1", "tip-1"), store.loadDeliveredIds())

        val second = engine.sync(now + 60_000L, tz)
        assertEquals(0, second.delivered)
        assertEquals(2, sink.posted.size)

        val tipDisabled = FakeStore(
            settings = PulseSettings(
                enabled = true,
                frequencyHours = 6,
                tipsEnabled = false,
                dailyLimit = 10,
            )
        )
        val filteredSink = FakeSink()
        val filteredEngine = PulseSyncEngine(
            FakeSource(feed = PulseSourceResult.Parsed(listOf(news, tip))),
            tipDisabled,
            filteredSink,
            "1.2.1",
        )
        val filtered = filteredEngine.sync(now, tz)
        assertEquals(1, filtered.delivered)
        assertEquals(listOf("news-1"), filteredSink.posted.map { it.id })

        val channelBlockedSink = FakeSink(blocked = setOf(PulseCategory.NEWS))
        val blockedStore = FakeStore(
            settings = PulseSettings(enabled = true, frequencyHours = 6, dailyLimit = 10)
        )
        val blockedEngine = PulseSyncEngine(
            FakeSource(feed = PulseSourceResult.Parsed(listOf(news, tip))),
            blockedStore,
            channelBlockedSink,
            "1.2.1",
        )
        assertEquals(1, blockedEngine.sync(now, tz).delivered)
        assertEquals(listOf("tip-1"), channelBlockedSink.posted.map { it.id })

        val disabledSource = FakeSource(feed = PulseSourceResult.Parsed(listOf(news)))
        val disabledEngine = PulseSyncEngine(
            disabledSource,
            FakeStore(settings = PulseSettings(enabled = false)),
            FakeSink(),
            "1.2.1",
        )
        assertEquals(0, disabledEngine.sync(now, tz).delivered)
        assertEquals(0, disabledSource.feedCalls)

        val allCategoriesOffSource = FakeSource(feed = PulseSourceResult.Parsed(listOf(news)))
        val allCategoriesOffSink = FakeSink()
        val allCategoriesOffEngine = PulseSyncEngine(
            allCategoriesOffSource,
            FakeStore(
                settings = PulseSettings(
                    enabled = true,
                    newsEnabled = false,
                    updatesEnabled = false,
                    tipsEnabled = false,
                    announcementsEnabled = false,
                )
            ),
            allCategoriesOffSink,
            "1.2.1",
        )
        assertEquals(0, allCategoriesOffEngine.sync(now, tz).delivered)
        assertEquals(0, allCategoriesOffSource.feedCalls)
        assertEquals(0, allCategoriesOffSource.releaseCalls)
        assertTrue(allCategoriesOffSink.posted.isEmpty())
    }

    @Test
    fun daily_limit_and_per_sync_batch_limit_are_enforced() {
        val now = utcMillis(12, 0)
        val tz = TimeZone.getTimeZone("UTC")
        val items = listOf(
            item("tip-1", PulseCategory.TIPS, 1L),
            item("tip-2", PulseCategory.TIPS, 2L),
            item("tip-3", PulseCategory.TIPS, 3L),
            item("tip-4", PulseCategory.TIPS, 4L),
            item("tip-5", PulseCategory.TIPS, 5L),
        )
        val sink = FakeSink()
        val store = FakeStore(
            settings = PulseSettings(enabled = true, frequencyHours = 6, dailyLimit = 4)
        )
        val engine = PulseSyncEngine(
            FakeSource(feed = PulseSourceResult.Parsed(items)),
            store,
            sink,
            "1.2.1",
        )
        val first = engine.sync(now, tz)
        assertEquals(PulsePolicy.MAX_PER_SYNC, first.delivered)
        assertEquals(listOf("tip-5", "tip-4", "tip-3"), sink.posted.map { it.id })

        val second = engine.sync(now + 1000L, tz)
        assertEquals(1, second.delivered)
        assertEquals("tip-2", sink.posted.last().id)

        val third = engine.sync(now + 2000L, tz)
        assertEquals(0, third.delivered)

        val nextDay = engine.sync(now + 24L * 60 * 60 * 1000, tz)
        assertEquals(1, nextDay.delivered)
        assertEquals("tip-1", sink.posted.last().id)
    }

    @Test
    fun network_failures_retry_and_partial_success_does_not() {
        val now = utcMillis(12, 0)
        val tz = TimeZone.getTimeZone("UTC")

        fun run(feed: PulseSourceResult, release: PulseSourceResult): Pair<PulseSyncOutcome, FakeSink> {
            val store = FakeStore(
                settings = PulseSettings(enabled = true, frequencyHours = 6, dailyLimit = 10)
            )
            val sink = FakeSink()
            val engine = PulseSyncEngine(
                FakeSource(feed = feed, release = release),
                store,
                sink,
                "1.2.1",
            )
            return engine.sync(now, tz).outcome to sink
        }

        assertEquals(
            PulseSyncOutcome.RETRY,
            run(PulseSourceResult.Failed, PulseSourceResult.Failed).first
        )
        assertEquals(
            PulseSyncOutcome.RETRY,
            run(PulseSourceResult.Failed, PulseSourceResult.NotConfigured).first
        )
        assertEquals(
            PulseSyncOutcome.SUCCESS,
            run(PulseSourceResult.Failed, PulseSourceResult.Parsed(emptyList())).first
        )
        val partial = run(
            PulseSourceResult.Parsed(listOf(item("tip-1"))),
            PulseSourceResult.Failed,
        )
        assertEquals(PulseSyncOutcome.SUCCESS, partial.first)
        assertEquals(1, partial.second.posted.size)
        assertEquals(
            PulseSyncOutcome.SUCCESS,
            run(PulseSourceResult.NotConfigured, PulseSourceResult.NotConfigured).first
        )

        val noPermission = FakeSink(permission = false)
        val noPermissionEngine = PulseSyncEngine(
            FakeSource(feed = PulseSourceResult.Failed, release = PulseSourceResult.Failed),
            FakeStore(settings = PulseSettings(enabled = true)),
            noPermission,
            "1.2.1",
        )
        assertEquals(
            PulseSyncOutcome.SUCCESS,
            noPermissionEngine.sync(now, tz).outcome
        )
    }

    @Test
    fun notification_ids_are_stable_distinct_and_do_not_collide_with_system_ids() {
        val first = PulsePolicy.notificationIdFor("tip-1")
        val again = PulsePolicy.notificationIdFor("tip-1")
        val other = PulsePolicy.notificationIdFor("tip-2")
        assertEquals(first, again)
        assertNotEquals(first, other)
        assertNotEquals(PulsePolicy.SUMMARY_NOTIFICATION_ID, first)
        assertNotEquals(PulsePolicy.TEST_NOTIFICATION_ID, first)
        assertTrue(PulsePolicy.isSafeHttpsUrl("https://example.com/path?q=1"))
        assertFalse(PulsePolicy.isSafeHttpsUrl("http://example.com"))
        assertFalse(PulsePolicy.isSafeHttpsUrl("https://user:pass@example.com"))
        assertFalse(PulsePolicy.isSafeHttpsUrl("https://example.com/has space"))
        assertFalse(PulsePolicy.isSafeHttpsUrl("javascript:alert(1)"))
    }
}
