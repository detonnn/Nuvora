package com.nuvora.browser.core

import android.content.Context
import java.io.File

/**
 * Loads the bundled filter list plus an optional, validated on-device cache.
 *
 * The cache is deliberately conservative: only domain-anchored network rules,
 * exception rules, and domain-scoped cosmetic rules are accepted. Generic cosmetic
 * rules from remote lists are ignored so an upstream list cannot hide arbitrary UI.
 */
object FilterListStore {
    private const val CACHE_DIR = "filters"
    private const val CACHE_FILE = "remote_filters.txt"
    private const val MAX_CACHE_BYTES = 2_000_000
    private const val MIN_CACHE_RULES = 100

    fun cacheFile(context: Context): File = File(context.filesDir, "$CACHE_DIR/$CACHE_FILE")

    fun loadBundled(context: Context): String = try {
        context.assets.open("filters/default_filters.txt")
            .bufferedReader(Charsets.UTF_8)
            .use { it.readText() }
    } catch (_: Exception) {
        ""
    }

    fun loadCached(context: Context): String? {
        val file = cacheFile(context)
        if (!file.isFile || file.length() <= 0L || file.length() > MAX_CACHE_BYTES) return null
        val text = try {
            file.readText(Charsets.UTF_8)
        } catch (_: Exception) {
            return null
        }
        return if (isValidCache(text)) text else null
    }

    fun loadCombined(context: Context): String {
        val bundled = loadBundled(context)
        val cached = loadCached(context)
        return if (cached.isNullOrBlank()) bundled else "$bundled\n$cached"
    }

    fun loadEngine(context: Context): AdblockEngine =
        AdblockEngine.fromFilterList(loadCombined(context))

    fun isValidCache(text: String): Boolean {
        if (text.isBlank()) return false
        if (text.toByteArray(Charsets.UTF_8).size > MAX_CACHE_BYTES) return false
        var rules = 0
        var parseable = 0
        for (rawLine in text.lineSequence()) {
            val line = rawLine.trim()
            if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) continue
            rules++
            if (line.startsWith("||") || line.startsWith("@@||") || line.contains("##") || line.contains("#@#")) {
                parseable++
            }
        }
        return rules >= MIN_CACHE_RULES && parseable >= MIN_CACHE_RULES
    }

    fun sanitizeRemote(text: String): String {
        val out = StringBuilder(text.length)
        for (rawLine in text.lineSequence()) {
            val line = rawLine.trim()
            if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) continue
            if (line.startsWith("||") || line.startsWith("@@||")) {
                out.append(line).append('\n')
                continue
            }
            val exceptionIdx = line.indexOf("#@#")
            if (exceptionIdx > 0) {
                out.append(line).append('\n')
                continue
            }
            val cosmeticIdx = line.indexOf("##")
            if (cosmeticIdx > 0) {
                out.append(line).append('\n')
            }
        }
        return out.toString()
    }

    fun writeCacheAtomic(file: File, text: String): Boolean {
        if (!isValidCache(text)) return false
        val parent = file.parentFile ?: return false
        val temp = File(parent, "${file.name}.tmp")
        return try {
            if (!parent.exists() && !parent.mkdirs()) return false
            temp.writeText(text, Charsets.UTF_8)
            if (temp.length() > MAX_CACHE_BYTES) {
                temp.delete()
                return false
            }
            if (file.exists() && !file.delete()) {
                temp.delete()
                return false
            }
            if (!temp.renameTo(file)) {
                file.writeText(text, Charsets.UTF_8)
                temp.delete()
            }
            true
        } catch (_: Exception) {
            temp.delete()
            false
        }
    }

    fun clear(context: Context) {
        cacheFile(context).delete()
    }
}
