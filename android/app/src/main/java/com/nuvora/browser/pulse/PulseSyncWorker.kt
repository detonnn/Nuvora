package com.nuvora.browser.pulse

import android.content.Context
import androidx.work.Worker
import androidx.work.WorkerParameters
import com.nuvora.browser.BuildConfig
import java.util.TimeZone

class PulseSyncWorker(
    appContext: Context,
    params: WorkerParameters,
) : Worker(appContext, params) {
    override fun doWork(): Result {
        return try {
            PulseNotifier.createChannels(applicationContext)
            val engine = PulseSyncEngine(
                source = PulseHttpSource(
                    feedUrl = BuildConfig.PULSE_FEED_URL,
                    releasesApiUrl = BuildConfig.PULSE_RELEASES_API_URL,
                ),
                store = PulsePrefs(applicationContext),
                sink = AndroidPulseSink(
                    applicationContext,
                    PulseNotifier(applicationContext),
                ),
                installedVersion = BuildConfig.VERSION_NAME,
            )
            val result = engine.sync(System.currentTimeMillis(), TimeZone.getDefault())
            if (result.outcome == PulseSyncOutcome.RETRY) Result.retry() else Result.success()
        } catch (_: Exception) {
            Result.retry()
        }
    }
}
