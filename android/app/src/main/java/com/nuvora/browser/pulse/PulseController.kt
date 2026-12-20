package com.nuvora.browser.pulse

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.util.TimeZone

class PulseController(
    private val activity: AppCompatActivity,
    private val uiWebViewProvider: () -> WebView?,
    private val requestNotificationPermission: () -> Unit,
    private val onToast: (String) -> Unit,
) {
    private val prefs = PulsePrefs(activity)
    private val notifier = PulseNotifier(activity)

    fun onCreate() {
        PulseNotifier.createChannels(activity)
        reconcile()
    }

    fun onResume() {
        PulseNotifier.createChannels(activity)
        reconcile()
        pushStateToUi()
    }

    fun stateJson(): JSONObject {
        val obj = prefs.loadSettings().toJson()
        obj.put("permission", currentPermissionStatus().key)
        return obj
    }

    fun updateSettings(payload: JSONObject): JSONObject {
        val previous = prefs.loadSettings()
        val next = PulseSettings.fromJson(payload, fallback = previous)
        prefs.saveSettings(next)
        if (next.enabled && !previous.enabled) {
            requestPermissionIfNeeded()
        }
        reconcile()
        val state = stateJson()
        pushStateToUi()
        return state
    }

    fun onPermissionResult(granted: Boolean) {
        reconcile()
        pushStateToUi()
        onToast(
            if (granted) {
                "Nuvora Pulse notifications enabled"
            } else {
                "Notification permission denied. You can enable it in Android system settings."
            }
        )
    }

    fun sendTestNotification(): JSONObject {
        val result = notifier.postTestNotification()
        return JSONObject().apply {
            put("ok", result.ok)
            if (!result.error.isNullOrBlank()) put("error", result.error)
        }
    }

    fun openSystemNotificationSettings(): JSONObject {
        return try {
            val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(intent)
            JSONObject().put("ok", true)
        } catch (_: Exception) {
            try {
                val fallback = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:${activity.packageName}"),
                ).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
                activity.startActivity(fallback)
                JSONObject().put("ok", true)
            } catch (_: Exception) {
                onToast("Open Android Settings → Apps → Nuvora → Notifications")
                JSONObject().put("ok", false)
            }
        }
    }

    fun pushStateToUi() {
        val webView = uiWebViewProvider() ?: return
        val json = stateJson().toString()
        webView.post {
            uiWebViewProvider()?.evaluateJavascript(
                "window.__nuvoraPulseState&&window.__nuvoraPulseState($json);",
                null,
            )
        }
    }

    private fun reconcile() {
        val settings = prefs.loadSettings()
        val granted = currentPermissionStatus() == PulsePermissionStatus.GRANTED
        val spec = PulseSchedulingPolicy.specFor(settings, granted)
        if (spec == null) {
            PulseScheduler.cancel(activity)
        } else {
            val delay = PulsePolicy.initialDelayUntilActiveMillis(
                System.currentTimeMillis(),
                TimeZone.getDefault(),
                settings,
            )
            PulseScheduler.schedule(activity, spec, delay)
        }
    }

    private fun runtimePermissionGranted(): Boolean =
        Build.VERSION.SDK_INT < PulsePolicy.API_TIRAMISU ||
            ContextCompat.checkSelfPermission(
                activity,
                Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED

    private fun currentPermissionStatus(): PulsePermissionStatus = PulsePermissionPolicy.status(
        apiLevel = Build.VERSION.SDK_INT,
        runtimeGranted = runtimePermissionGranted(),
        appNotificationsEnabled = NotificationManagerCompat.from(activity).areNotificationsEnabled(),
        permissionRequested = prefs.wasPermissionRequested(),
    )

    private fun requestPermissionIfNeeded() {
        val appEnabled = NotificationManagerCompat.from(activity).areNotificationsEnabled()
        val runtimeGranted = runtimePermissionGranted()
        val alreadyRequested = prefs.wasPermissionRequested()
        if (PulsePermissionPolicy.shouldRequestPermission(
                apiLevel = Build.VERSION.SDK_INT,
                runtimeGranted = runtimeGranted,
                permissionRequested = alreadyRequested,
            )
        ) {
            prefs.markPermissionRequested()
            try {
                requestNotificationPermission()
            } catch (_: Exception) {
                onToast("Could not open notification permission prompt.")
            }
        } else if (!runtimeGranted && alreadyRequested) {
            onToast("Notification permission is blocked. Enable it in Android system settings.")
        } else if (runtimeGranted && !appEnabled) {
            onToast("Notifications are blocked in Android system settings.")
        }
    }
}
