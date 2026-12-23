package com.nuvora.browser.downloads

import android.Manifest
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import android.util.LruCache
import android.util.Size
import android.webkit.CookieManager
import android.webkit.MimeTypeMap
import android.webkit.URLUtil
import androidx.core.content.ContextCompat
import com.nuvora.browser.core.UrlPolicy
import com.nuvora.browser.model.DownloadRecord
import com.nuvora.browser.storage.NuvoraDatabase
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream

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
    private val iconCache = LruCache<String, String>(64)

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
            ?: return stored.map { rec ->
                rec.copy(
                    canRetry = (rec.status == "failed" || rec.status == "missing") &&
                        UrlPolicy.isValidDownloadUrl(rec.url)
                )
            }

        return stored.map { rec ->
            val live = if (rec.systemDownloadId > 0L && rec.status != "failed") {
                queryLiveStatus(dm, rec)
            } else {
                rec
            }
            enrichDownloadRecord(dm, live)
        }
    }

    private fun enrichDownloadRecord(dm: DownloadManager, rec: DownloadRecord): DownloadRecord {
        if (rec.status == "completed") {
            val uri = resolveDownloadUri(dm, rec)
            val exists = uri != null
            val resolvedMime = if (uri != null) {
                val resolverMime = try {
                    context.contentResolver.getType(uri)
                } catch (_: Exception) {
                    null
                }
                resolveMimeType(rec.mimeType, resolverMime, rec.fileName)
            } else {
                resolveMimeType(rec.mimeType, null, rec.fileName)
            }
            return if (exists) {
                rec.copy(
                    mimeType = resolvedMime,
                    fileExists = true,
                    canOpen = true,
                    canRetry = false,
                    requiresConfirmation = isInstallableOrExecutable(rec.fileName, resolvedMime),
                )
            } else {
                iconCache.evictAll()
                rec.copy(
                    status = "missing",
                    mimeType = resolvedMime,
                    errorReason = rec.errorReason ?: "File was moved or deleted.",
                    fileExists = false,
                    canOpen = false,
                    canRetry = UrlPolicy.isValidDownloadUrl(rec.url),
                    requiresConfirmation = false,
                )
            }
        }
        return rec.copy(
            mimeType = resolveMimeType(rec.mimeType, null, rec.fileName),
            fileExists = if (rec.status == "missing") false else rec.fileExists,
            canOpen = false,
            canRetry = (rec.status == "failed" || rec.status == "missing") &&
                UrlPolicy.isValidDownloadUrl(rec.url),
        )
    }

    /**
     * Resolves a verified, readable `content://` URI for a downloaded file using three safe tiers:
     * 1. `DownloadManager.getUriForDownloadedFile(systemDownloadId)`
     * 2. `DownloadManager.Query` `COLUMN_MEDIAPROVIDER_URI` / `COLUMN_LOCAL_URI`
     * 3. Scoped-storage `MediaStore.Downloads` lookup by exact `DISPLAY_NAME` (API 29+)
     */
    private fun resolveDownloadUri(dm: DownloadManager, rec: DownloadRecord): Uri? {
        if (rec.systemDownloadId > 0L) {
            val primary = try {
                dm.getUriForDownloadedFile(rec.systemDownloadId)
            } catch (_: Exception) {
                null
            }
            if (primary != null && isReadableContentUri(primary)) {
                return primary
            }

            // Tier 2: Query DownloadManager metadata columns directly (OEM ROM compatibility).
            val queried = try {
                dm.query(DownloadManager.Query().setFilterById(rec.systemDownloadId))?.use { c ->
                    if (!c.moveToFirst()) return@use null
                    val mediaIdx = c.getColumnIndex(DownloadManager.COLUMN_MEDIAPROVIDER_URI)
                    val mediaUriStr = if (mediaIdx >= 0) c.getString(mediaIdx) else null
                    if (!mediaUriStr.isNullOrBlank()) {
                        val parsed = Uri.parse(mediaUriStr)
                        if (isReadableContentUri(parsed)) return@use parsed
                    }
                    val localIdx = c.getColumnIndex(DownloadManager.COLUMN_LOCAL_URI)
                    val localUriStr = if (localIdx >= 0) c.getString(localIdx) else null
                    if (!localUriStr.isNullOrBlank()) {
                        val parsed = Uri.parse(localUriStr)
                        if (isReadableContentUri(parsed)) return@use parsed
                    }
                    null
                }
            } catch (_: Exception) {
                null
            }
            if (queried != null) return queried
        }

        // Tier 3: MediaStore.Downloads lookup by DISPLAY_NAME (handles pre-migration / updated rows).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && rec.fileName.isNotBlank()) {
            return try {
                val collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI
                val projection = arrayOf(MediaStore.MediaColumns._ID)
                val selection = "${MediaStore.MediaColumns.DISPLAY_NAME} = ?"
                val selectionArgs = arrayOf(rec.fileName)
                context.contentResolver.query(
                    collection,
                    projection,
                    selection,
                    selectionArgs,
                    "${MediaStore.MediaColumns.DATE_MODIFIED} DESC"
                )?.use { c ->
                    while (c.moveToNext()) {
                        val itemId = c.getLong(0)
                        val candidate = Uri.withAppendedPath(collection, itemId.toString())
                        if (isReadableContentUri(candidate)) {
                            return@use candidate
                        }
                    }
                    null
                }
            } catch (_: Exception) {
                null
            }
        }
        return null
    }

    private fun isReadableContentUri(uri: Uri): Boolean {
        if (!"content".equals(uri.scheme, ignoreCase = true)) return false
        try {
            if (context.contentResolver.openAssetFileDescriptor(uri, "r")?.use { true } == true) {
                return true
            }
        } catch (_: Exception) {
        }
        return try {
            context.contentResolver.openInputStream(uri)?.use { true } == true
        } catch (_: Exception) {
            false
        }
    }

    /**
     * Opens a completed download directly through Android's appropriate viewer app
     * using a secure `content://` URI with temporary read permission.
     */
    fun openDownload(id: Long): Result<Unit> {
        val (rec, uriAndMime) = resolveReadableDownload(id).getOrElse { return Result.failure(it) }
        val (uri, mime) = uriAndMime

        val viewIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, mime)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }

        return try {
            context.startActivity(viewIntent)
            Result.success(Unit)
        } catch (_: ActivityNotFoundException) {
            val msg = "No installed app can open this file type ($mime)."
            onToastFeedback(msg)
            Result.failure(IllegalStateException(msg))
        } catch (e: Exception) {
            val msg = "Could not open ${rec.fileName}."
            onToastFeedback(msg)
            Result.failure(IllegalStateException(msg, e))
        }
    }

    private fun resolveReadableDownload(id: Long): Result<Pair<DownloadRecord, Pair<Uri, String>>> {
        val rec = database.listDownloadRecords(200).firstOrNull { it.id == id }
            ?: return Result.failure(IllegalArgumentException("Download record not found."))
        val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as? DownloadManager
            ?: return Result.failure(IllegalStateException("Android DownloadManager is unavailable."))
        val uri = resolveDownloadUri(dm, rec)
            ?: return Result.failure(IllegalStateException("File was moved or deleted from your device."))
        if (!"content".equals(uri.scheme, ignoreCase = true)) {
            return Result.failure(SecurityException("Refusing to expose non-content URI."))
        }
        val resolverMime = try {
            context.contentResolver.getType(uri)
        } catch (_: Exception) {
            null
        }
        val mime = resolveMimeType(rec.mimeType, resolverMime, rec.fileName)
        return Result.success(rec to (uri to mime))
    }

    /**
     * Extracts a real native Android icon or thumbnail for a completed download as a compact
     * PNG data URL. Never installs or executes downloaded APKs or files.
     */
    fun getDownloadIconDataUrl(id: Long): String? {
        val (rec, uriAndMime) = resolveReadableDownload(id).getOrNull() ?: return null
        val (uri, mime) = uriAndMime
        val cacheKey = "${rec.id}:$uri"
        iconCache.get(cacheKey)?.let { return it }

        val bitmap: Bitmap? = try {
            when {
                isInstallableOrExecutable(rec.fileName, mime) -> extractApkIconBitmap(uri)
                mime.startsWith("image/") -> extractImageThumbnail(uri, 96)
                mime.startsWith("video/") -> extractVideoThumbnail(uri, 96)
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> {
                    try {
                        context.contentResolver.loadThumbnail(uri, Size(96, 96), null)
                    } catch (_: Exception) {
                        extractSystemViewerIcon(uri, mime)
                    }
                }
                else -> extractSystemViewerIcon(uri, mime)
            }
        } catch (_: Exception) {
            null
        } ?: extractSystemViewerIcon(uri, mime)

        val bmp = bitmap ?: return null
        return try {
            val out = ByteArrayOutputStream()
            bmp.compress(Bitmap.CompressFormat.PNG, 90, out)
            val dataUrl = "data:image/png;base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
            iconCache.put(cacheKey, dataUrl)
            dataUrl
        } catch (_: Exception) {
            null
        } finally {
            try {
                if (!bmp.isRecycled) bmp.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private fun extractImageThumbnail(uri: Uri, targetSize: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.contentResolver.openInputStream(uri)?.use { stream ->
            BitmapFactory.decodeStream(stream, null, bounds)
        }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= targetSize && bounds.outHeight / (sample * 2) >= targetSize) {
            sample *= 2
        }
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        val decoded = context.contentResolver.openInputStream(uri)?.use { stream ->
            BitmapFactory.decodeStream(stream, null, opts)
        } ?: return null
        return scaleBitmapFit(decoded, targetSize)
    }

    private fun extractVideoThumbnail(uri: Uri, targetSize: Int): Bitmap? {
        val retriever = MediaMetadataRetriever()
        return try {
            retriever.setDataSource(context, uri)
            val frame = retriever.getFrameAtTime(0L, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                ?: return null
            scaleBitmapFit(frame, targetSize)
        } catch (_: Exception) {
            null
        } finally {
            try {
                retriever.release()
            } catch (_: Exception) {
            }
        }
    }

    private fun extractApkIconBitmap(uri: Uri): Bitmap? {
        val probeDir = File(context.cacheDir, "apk_icon_probe").apply { mkdirs() }
        val tmpApk = File.createTempFile("icon_", ".apk", probeDir)
        return try {
            context.contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(tmpApk).use { output ->
                    input.copyTo(output, bufferSize = 32 * 1024)
                }
            } ?: return null
            val pm = context.packageManager
            val pkgInfo = pm.getPackageArchiveInfo(tmpApk.absolutePath, 0) ?: return null
            val appInfo = pkgInfo.applicationInfo ?: return null
            appInfo.sourceDir = tmpApk.absolutePath
            appInfo.publicSourceDir = tmpApk.absolutePath
            val drawable = appInfo.loadIcon(pm)
            drawableToBitmap(drawable, 96)
        } catch (_: Exception) {
            null
        } finally {
            try {
                tmpApk.delete()
            } catch (_: Exception) {
            }
        }
    }

    private fun extractSystemViewerIcon(uri: Uri, mime: String): Bitmap? {
        return try {
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val resolve = context.packageManager.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY)
                .firstOrNull() ?: return null
            drawableToBitmap(resolve.loadIcon(context.packageManager), 96)
        } catch (_: Exception) {
            null
        }
    }

    private fun drawableToBitmap(drawable: Drawable, size: Int): Bitmap {
        val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        drawable.setBounds(0, 0, canvas.width, canvas.height)
        drawable.draw(canvas)
        return bmp
    }

    private fun scaleBitmapFit(source: Bitmap, maxDim: Int): Bitmap {
        val w = source.width
        val h = source.height
        if (w <= maxDim && h <= maxDim) return source
        val ratio = minOf(maxDim.toFloat() / w.toFloat(), maxDim.toFloat() / h.toFloat())
        val outW = (w * ratio).toInt().coerceAtLeast(1)
        val outH = (h * ratio).toInt().coerceAtLeast(1)
        val scaled = Bitmap.createScaledBitmap(source, outW, outH, true)
        if (scaled !== source) {
            try {
                source.recycle()
            } catch (_: Exception) {
            }
        }
        return scaled
    }

    /**
     * Opens the Android system "Open with" chooser using a secure `content://` URI
     * with temporary read permission.
     */
    fun openDownloadWith(id: Long): Result<Unit> {
        val (rec, uriAndMime) = resolveReadableDownload(id).getOrElse { return Result.failure(it) }
        val (uri, mime) = uriAndMime
        val target = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, mime)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val chooser = Intent.createChooser(target, "Open ${rec.fileName} with").apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            context.startActivity(chooser)
            Result.success(Unit)
        } catch (_: ActivityNotFoundException) {
            val msg = "No installed app can open this file type ($mime)."
            onToastFeedback(msg)
            Result.failure(IllegalStateException(msg))
        } catch (e: Exception) {
            val msg = "Could not show Open with chooser."
            onToastFeedback(msg)
            Result.failure(IllegalStateException(msg, e))
        }
    }

    /**
     * Shares a completed download through the Android Sharesheet using a secure `content://` URI
     * with temporary read permission.
     */
    fun shareDownload(id: Long): Result<Unit> {
        val (rec, uriAndMime) = resolveReadableDownload(id).getOrElse { return Result.failure(it) }
        val (uri, mime) = uriAndMime
        val send = Intent(Intent.ACTION_SEND).apply {
            type = mime
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, rec.fileName)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val chooser = Intent.createChooser(send, "Share ${rec.fileName}").apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            context.startActivity(chooser)
            Result.success(Unit)
        } catch (e: Exception) {
            val msg = "Could not share downloaded file."
            onToastFeedback(msg)
            Result.failure(IllegalStateException(msg, e))
        }
    }

    /**
     * Removes a record from Nuvora's download history without deleting the file from device storage.
     */
    fun removeDownloadFromHistory(id: Long): Boolean {
        return database.deleteDownloadRecord(id)
    }

    /**
     * Retries a failed or missing download by re-enqueueing its original validated HTTP/HTTPS URL.
     */
    fun retryDownload(id: Long): Result<DownloadRecord> {
        val rec = database.listDownloadRecords(200).firstOrNull { it.id == id }
            ?: return Result.failure(IllegalArgumentException("Download record not found."))
        if (!UrlPolicy.isValidDownloadUrl(rec.url)) {
            return Result.failure(IllegalArgumentException("Only valid HTTP/HTTPS downloads can be retried."))
        }
        return enqueueDownload(
            rawUrl = rec.url,
            mimeType = rec.mimeType.ifBlank { null },
        )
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

        private val EXTENSION_MIME_FALLBACK = mapOf(
            "pdf" to "application/pdf",
            "txt" to "text/plain",
            "csv" to "text/csv",
            "json" to "application/json",
            "xml" to "application/xml",
            "html" to "text/html",
            "htm" to "text/html",
            "jpg" to "image/jpeg",
            "jpeg" to "image/jpeg",
            "png" to "image/png",
            "gif" to "image/gif",
            "webp" to "image/webp",
            "svg" to "image/svg+xml",
            "mp3" to "audio/mpeg",
            "m4a" to "audio/mp4",
            "wav" to "audio/wav",
            "ogg" to "audio/ogg",
            "mp4" to "video/mp4",
            "webm" to "video/webm",
            "mkv" to "video/x-matroska",
            "zip" to "application/zip",
            "rar" to "application/vnd.rar",
            "7z" to "application/x-7z-compressed",
            "tar" to "application/x-tar",
            "gz" to "application/gzip",
            "doc" to "application/msword",
            "docx" to "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "xls" to "application/vnd.ms-excel",
            "xlsx" to "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "ppt" to "application/vnd.ms-powerpoint",
            "pptx" to "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "apk" to "application/vnd.android.package-archive",
            "epub" to "application/epub+zip",
        )

        internal fun guessMimeFromFileName(fileName: String): String? {
            val dot = fileName.lastIndexOf('.')
            if (dot < 0 || dot >= fileName.length - 1) return null
            val ext = fileName.substring(dot + 1).lowercase()
            EXTENSION_MIME_FALLBACK[ext]?.let { return it }
            return try {
                MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
            } catch (_: Exception) {
                null
            }
        }

        internal fun resolveMimeType(
            storedMime: String?,
            resolverMime: String?,
            fileName: String,
        ): String {
            val cleanResolver = resolverMime?.trim()?.substringBefore(';')?.lowercase().orEmpty()
            if (cleanResolver.isNotEmpty() && cleanResolver != "application/octet-stream" && cleanResolver != "*/*") {
                return cleanResolver
            }
            val cleanStored = storedMime?.trim()?.substringBefore(';')?.lowercase().orEmpty()
            if (cleanStored.isNotEmpty() && cleanStored != "application/octet-stream" && cleanStored != "*/*") {
                return cleanStored
            }
            return guessMimeFromFileName(fileName) ?: "application/octet-stream"
        }

        internal fun isInstallableOrExecutable(fileName: String, mimeType: String): Boolean {
            val lowerName = fileName.lowercase()
            val lowerMime = mimeType.lowercase()
            return lowerMime == "application/vnd.android.package-archive" ||
                lowerName.endsWith(".apk") ||
                lowerName.endsWith(".xapk")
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
