package com.nuvora.browser.pulse

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.nuvora.browser.MainActivity
import com.nuvora.browser.R
import com.nuvora.browser.core.UrlPolicy

class PulseNotifier(private val context: Context) {
    private val appContext = context.applicationContext

    fun isChannelEnabled(category: PulseCategory): Boolean {
        createChannels(appContext)
        val manager = appContext.getSystemService(NotificationManager::class.java) ?: return true
        val channel = manager.getNotificationChannel(category.channelId) ?: return true
        return channel.importance != NotificationManager.IMPORTANCE_NONE
    }

    @SuppressLint("MissingPermission")
    fun post(item: PulseItem): Boolean {
        if (!hasNotificationPermission(appContext)) return false
        if (!isChannelEnabled(item.category)) return false
        val notificationId = PulsePolicy.notificationIdFor(item.id)
        val notification = NotificationCompat.Builder(appContext, item.category.channelId)
            .setSmallIcon(R.drawable.ic_nuvora_pulse)
            .setContentTitle(item.title)
            .setContentText(item.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(item.body))
            .setSubText(categoryLabel(item.category))
            .setWhen(item.publishedAt * 1000L)
            .setShowWhen(true)
            .setCategory(NotificationCompat.CATEGORY_RECOMMENDATION)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setAutoCancel(true)
            .setGroup(PULSE_GROUP_KEY)
            .setContentIntent(buildContentIntent(item.url, notificationId))
            .build()
        return try {
            NotificationManagerCompat.from(appContext).notify(notificationId, notification)
            updateGroupSummary()
            true
        } catch (_: SecurityException) {
            false
        }
    }

    @SuppressLint("MissingPermission")
    fun postTestNotification(): PulseTestResult {
        if (!hasNotificationPermission(appContext)) {
            return PulseTestResult(false, "Notification permission is not granted")
        }
        if (!isChannelEnabled(PulseCategory.ANNOUNCEMENTS)) {
            return PulseTestResult(
                false,
                "Nuvora Announcements notifications are blocked in system settings"
            )
        }
        val body = appContext.getString(R.string.pulse_test_body)
        val notification = NotificationCompat.Builder(appContext, PulseCategory.ANNOUNCEMENTS.channelId)
            .setSmallIcon(R.drawable.ic_nuvora_pulse)
            .setContentTitle(appContext.getString(R.string.pulse_test_title))
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setSubText(categoryLabel(PulseCategory.ANNOUNCEMENTS))
            .setWhen(System.currentTimeMillis())
            .setShowWhen(true)
            .setAutoCancel(true)
            .setContentIntent(
                buildContentIntent(null, PulsePolicy.TEST_NOTIFICATION_ID)
            )
            .build()
        return try {
            NotificationManagerCompat.from(appContext)
                .notify(PulsePolicy.TEST_NOTIFICATION_ID, notification)
            PulseTestResult(true, null)
        } catch (_: SecurityException) {
            PulseTestResult(false, "Notification permission is not granted")
        } catch (_: Exception) {
            PulseTestResult(false, "Could not post test notification")
        }
    }

    private fun buildContentIntent(url: String?, requestCode: Int): PendingIntent {
        val intent = Intent(appContext, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            putExtra(PulseIntents.EXTRA_TARGET_URL, url ?: UrlPolicy.SETTINGS_URL)
        }
        return PendingIntent.getActivity(
            appContext,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    @SuppressLint("MissingPermission")
    private fun updateGroupSummary() {
        val manager = appContext.getSystemService(NotificationManager::class.java) ?: return
        val active = try {
            manager.activeNotifications.toList()
        } catch (_: Exception) {
            emptyList()
        }
        val children = active.filter {
            it.notification.group == PULSE_GROUP_KEY &&
                it.id != PulsePolicy.SUMMARY_NOTIFICATION_ID
        }
        val compat = NotificationManagerCompat.from(appContext)
        if (children.size < 2) {
            try {
                compat.cancel(PulsePolicy.SUMMARY_NOTIFICATION_ID)
            } catch (_: Exception) {
            }
            return
        }
        val channelId = children.first().notification.channelId
            ?.takeIf { it.isNotBlank() }
            ?: PulseCategory.UPDATES.channelId
        val channel = manager.getNotificationChannel(channelId)
        if (channel != null && channel.importance == NotificationManager.IMPORTANCE_NONE) return

        val inbox = NotificationCompat.InboxStyle()
            .setSummaryText("${children.size} notifications")
        children.take(5).forEach { statusBarNotification ->
            val title = statusBarNotification.notification.extras
                .getCharSequence(Notification.EXTRA_TITLE)
                ?.toString()
            if (!title.isNullOrBlank()) inbox.addLine(title)
        }
        val summary = NotificationCompat.Builder(appContext, channelId)
            .setSmallIcon(R.drawable.ic_nuvora_pulse)
            .setContentTitle(appContext.getString(R.string.pulse_summary_title))
            .setContentText("${children.size} new notifications")
            .setStyle(inbox)
            .setGroup(PULSE_GROUP_KEY)
            .setGroupSummary(true)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(buildContentIntent(null, PulsePolicy.SUMMARY_NOTIFICATION_ID))
            .build()
        try {
            compat.notify(PulsePolicy.SUMMARY_NOTIFICATION_ID, summary)
        } catch (_: Exception) {
        }
    }

    private fun categoryLabel(category: PulseCategory): String = appContext.getString(
        when (category) {
            PulseCategory.NEWS -> R.string.pulse_channel_news
            PulseCategory.UPDATES -> R.string.pulse_channel_updates
            PulseCategory.TIPS -> R.string.pulse_channel_tips
            PulseCategory.ANNOUNCEMENTS -> R.string.pulse_channel_announcements
        }
    )

    companion object {
        const val PULSE_GROUP_KEY = "com.nuvora.browser.PULSE"

        fun hasNotificationPermission(context: Context): Boolean {
            val appContext = context.applicationContext
            if (!NotificationManagerCompat.from(appContext).areNotificationsEnabled()) return false
            return Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                ContextCompat.checkSelfPermission(
                    appContext,
                    Manifest.permission.POST_NOTIFICATIONS
                ) == PackageManager.PERMISSION_GRANTED
        }

        fun createChannels(context: Context) {
            val appContext = context.applicationContext
            val manager = appContext.getSystemService(NotificationManager::class.java) ?: return
            for (category in PulseCategory.entries) {
                val nameRes = when (category) {
                    PulseCategory.NEWS -> R.string.pulse_channel_news
                    PulseCategory.UPDATES -> R.string.pulse_channel_updates
                    PulseCategory.TIPS -> R.string.pulse_channel_tips
                    PulseCategory.ANNOUNCEMENTS -> R.string.pulse_channel_announcements
                }
                val descRes = when (category) {
                    PulseCategory.NEWS -> R.string.pulse_channel_news_desc
                    PulseCategory.UPDATES -> R.string.pulse_channel_updates_desc
                    PulseCategory.TIPS -> R.string.pulse_channel_tips_desc
                    PulseCategory.ANNOUNCEMENTS -> R.string.pulse_channel_announcements_desc
                }
                val channel = NotificationChannel(
                    category.channelId,
                    appContext.getString(nameRes),
                    NotificationManager.IMPORTANCE_DEFAULT,
                ).apply {
                    description = appContext.getString(descRes)
                    setShowBadge(true)
                }
                manager.createNotificationChannel(channel)
            }
        }
    }
}

class AndroidPulseSink(
    context: Context,
    private val notifier: PulseNotifier,
) : PulseNotificationSink {
    private val appContext = context.applicationContext
    override fun hasPermission(): Boolean = PulseNotifier.hasNotificationPermission(appContext)
    override fun isChannelEnabled(category: PulseCategory): Boolean =
        notifier.isChannelEnabled(category)
    override fun post(item: PulseItem): Boolean = notifier.post(item)
}
