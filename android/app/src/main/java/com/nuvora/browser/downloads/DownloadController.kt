package com.nuvora.browser.downloads

import android.Manifest
import android.app.DownloadManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.webkit.CookieManager
import android.webkit.URLUtil
import androidx.core.content.ContextCompat
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.model.DownloadRecord
import com.nuvora.browser.storage.NuvoraDatabase

/**
 * Handles Android WebView file downloads safely via Android's native `DownloadManager`.
 *
 * - Validates download URLs (`http://` and `https://` only; explains `blob:`/`data:` limitation clearly)
 * - Requests `WRITE_EXTERNAL_STORAGE` only on Android 8.0–9.0 (API 26–28)
 * - Listens to `DownloadManager.ACTION_DOWNLOAD_COMPLETE` to update SQLite and toast completion/errors
 * - Stores files in the user-accessible system `Downloads` directory
 */
class DownloadController(
    private val context: Context,
    private val database: NuvoraDatabase,
    private val onRequestLegacyStoragePermission: (PendingDownload) -> Unit,
    private val onToastFeedback: (String) -> Unit,
) {
    data class PendingDownload(
        val url: String,
        val userAgent: String?,
        val contentDisposition: String?,
        val mimeType: String?,
    )

    private var pendingDownload: PendingDownload? = null
    private var receiverRegistered = false

    private val completionReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context?, intent: Intent?) {
            if (intent?.action != DownloadManager.ACTION_DOWNLOAD_COMPLETE) return
            val completedSysId = intent.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -1L)
            if (completedSysId <= 0L) return

            val match = database.listDownloadRecords(100)
                .firstOrNull { it.systemDownloadId == completedSysId } ?: return
            val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager ?: return
            val updated = queryLiveStatus(dm, match)
            when (updated.status) {
                "completed" -> onToastFeedback("Download complete: ${updated.fileName}")
                "failed" -> onToastFeedback(
                    "Download failed (${updated.fileName}): ${updated.errorReason ?: "Unknown error"}"
                )
            }
        }
    }

    fun registerCompletionReceiver() {
        if (receiverRegistered) return
        try {
            ContextCompat.registerReceiver(
                context,
                completionReceiver,
                IntentFilter(DownloadManager.ACTION_DOWNLOAD_COMPLETE),
                ContextCompat.RECEIVER_EXPORTED
            )
            receiverRegistered = true
        } catch (_: Exception) {
        }
    }

    fun unregisterCompletionReceiver() {
        if (!receiverRegistered) return
        try {
            context.unregisterReceiver(completionReceiver)
        } catch (_: Exception) {
        } finally {
            receiverRegistered = false
        }
    }

    fun enqueueDownload(
        rawUrl: String,
        userAgent: String? = null,
        contentDisposition: String? = null,
        mimeType: String? = null,
    ): Result<DownloadRecord> {
        val url = rawUrl.trim()
        val low = url.lowercase()
        if (low.startsWith("blob:") || low.startsWith("data:")) {
            val msg = "In-memory blob/data downloads are not supported yet."
            onToastFeedback(msg)
            return Result.failure(IllegalArgumentException(msg))
        }
        if (!UrlPolicy.isValidDownloadUrl(url)) {
            val msg = "Download blocked: only valid HTTP and HTTPS URLs are supported."
            onToastFeedback(msg)
            return Result.failure(IllegalArgumentException(msg))
        }

        val safeFileName = sanitizeFileName(
            URLUtil.guessFileName(url, contentDisposition, mimeType)
        )

        // Android 8.0–9.0 (API 26–28) requires runtime WRITE_EXTERNAL_STORAGE for public Downloads
        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.P) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.WRITE_EXTERNAL_STORAGE
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                val pending = PendingDownload(url, userAgent, contentDisposition, mimeType)
                pendingDownload = pending
                onRequestLegacyStoragePermission(pending)
                return Result.failure(SecurityException("Storage permission required to start download."))
            }
        }

        val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager
        if (dm == null) {
            val err = "Android DownloadManager is unavailable on this device."
            onToastFeedback(err)
            return Result.failure(IllegalStateException(err))
        }

        return try {
            val request = DownloadManager.Request(Uri.parse(url)).apply {
                setTitle(safeFileName)
                setDescription("Downloading via Nuvora")
                if (!mimeType.isNullOrBlank()) {
                    setMimeType(mimeType)
                }
                if (!userAgent.isNullOrBlank()) {
                    addRequestHeader("User-Agent", userAgent)
                }
                val cookies = try {
                    CookieManager.getInstance().getCookie(url)
                } catch (_: Exception) {
                    null
                }
                if (!cookies.isNullOrBlank()) {
                    addRequestHeader("Cookie", cookies)
                }
                setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                setAllowedOverMetered(true)
                setAllowedOverRoaming(true)
                setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, safeFileName)
            }

            val sysId = dm.enqueue(request)
            val rowId = database.addDownloadRecord(
                systemDownloadId = sysId,
                url = url,
                fileName = safeFileName,
                mimeType = mimeType.orEmpty(),
                status = "running",
            )
            onToastFeedback("Downloading $safeFileName")
            val record = listDownloadsWithLiveStatus().firstOrNull { it.id == rowId }
                ?: DownloadRecord(
                    id = rowId,
                    systemDownloadId = sysId,
                    url = url,
                    fileName = safeFileName,
                    mimeType = mimeType.orEmpty(),
                    status = "running",
                    createdAt = System.currentTimeMillis() / 1000L,
                )
            Result.success(record)
        } catch (e: Exception) {
            val errMsg = e.message ?: "Download failed to start"
            database.addDownloadRecord(
                systemDownloadId = -1L,
                url = url,
                fileName = safeFileName,
                mimeType = mimeType.orEmpty(),
                status = "failed",
                errorReason = errMsg,
            )
            onToastFeedback("Download error: $errMsg")
            Result.failure(e)
        }
    }

    fun onStoragePermissionResult(granted: Boolean) {
        val pending = pendingDownload ?: return
        pendingDownload = null
        if (granted) {
            enqueueDownload(
                rawUrl = pending.url,
                userAgent = pending.userAgent,
                contentDisposition = pending.contentDisposition,
                mimeType = pending.mimeType,
            )
        } else {
            onToastFeedback("Download cancelled: storage permission denied.")
        }
    }

    fun listDownloadsWithLiveStatus(): List<DownloadRecord> {
        val stored = database.listDownloadRecords(100)
        if (stored.isEmpty()) return emptyList()

        val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager
            ?: return stored

        return stored.map { rec ->
            if (rec.systemDownloadId <= 0L || rec.status == "completed" || rec.status == "failed") {
                rec
            } else {
                queryLiveStatus(dm, rec)
            }
        }
    }

    fun clearDownloadHistory() {
        database.clearDownloadRecords()
    }

    private fun queryLiveStatus(dm: DownloadManager, rec: DownloadRecord): DownloadRecord {
        val query = DownloadManager.Query().setFilterById(rec.systemDownloadId)
        return try {
            dm.query(query)?.use { c ->
                if (!c.moveToFirst()) return rec
                val statusInt = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS))
                val reasonInt = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_REASON))
                val downloaded = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
                val total = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES))

                val mappedStatus = when (statusInt) {
                    DownloadManager.STATUS_SUCCESSFUL -> "completed"
                    DownloadManager.STATUS_FAILED -> "failed"
                    DownloadManager.STATUS_PAUSED, DownloadManager.STATUS_PENDING -> "pending"
                    else -> "running"
                }
                val errText = if (statusInt == DownloadManager.STATUS_FAILED) {
                    describeFailureReason(reasonInt)
                } else {
                    null
                }

                if (mappedStatus != rec.status || (total > 0 && total != rec.bytesTotal)) {
                    database.updateDownloadStatus(rec.id, mappedStatus, total, errText)
                }

                rec.copy(
                    status = mappedStatus,
                    bytesDownloaded = downloaded.coerceAtLeast(0L),
                    bytesTotal = total,
                    errorReason = errText ?: rec.errorReason,
                )
            } ?: rec
        } catch (_: Exception) {
            rec
        }
    }

    companion object {
        internal fun sanitizeFileName(raw: String): String {
            val cleaned = raw
                .replace(Regex("""\.+[\\/]"""), "")
                .replace(Regex("""[\\/:*?"<>|\u0000-\u001F]"""), "_")
                .trim()
                .trim('.', '_')
            return if (cleaned.isEmpty()) "download_${System.currentTimeMillis()}.bin" else cleaned.take(180)
        }

        private fun describeFailureReason(reason: Int): String = when (reason) {
            DownloadManager.ERROR_CANNOT_RESUME -> "Cannot resume download"
            DownloadManager.ERROR_DEVICE_NOT_FOUND -> "Storage device not found"
            DownloadManager.ERROR_FILE_ALREADY_EXISTS -> "File already exists"
            DownloadManager.ERROR_FILE_ERROR -> "Storage write error"
            DownloadManager.ERROR_HTTP_DATA_ERROR -> "Network connection interrupted"
            DownloadManager.ERROR_INSUFFICIENT_SPACE -> "Insufficient storage space"
            DownloadManager.ERROR_TOO_MANY_REDIRECTS -> "Too many redirects"
            DownloadManager.ERROR_UNHANDLED_HTTP_CODE -> "Server returned an error"
            else -> "Download failed (HTTP/system code $reason)"
        }
    }
}
