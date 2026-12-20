package com.nuvora.browser.pulse

import org.json.JSONObject
import java.time.OffsetDateTime

sealed class PulseReleaseResult {
    data class Update(val item: PulseItem) : PulseReleaseResult()
    object NoUpdate : PulseReleaseResult()
    object Invalid : PulseReleaseResult()
}

object PulseFeedParser {
    private val RELEASE_TAG_REGEX =
        Regex("^v?\\d+\\.\\d+\\.\\d+(?:[-.][0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?$")

    /** Returns null when the feed envelope itself is invalid; invalid items are skipped. */
    fun parseFeed(raw: String): List<PulseItem>? {
        if (raw.isBlank() || raw.toByteArray(Charsets.UTF_8).size > PulsePolicy.MAX_RESPONSE_BYTES) {
            return null
        }
        val root = try {
            JSONObject(raw)
        } catch (_: Exception) {
            return null
        }
        if (root.optInt("schema", -1) != 1) return null
        val items = root.optJSONArray("items") ?: return null
        if (items.length() > PulsePolicy.MAX_FEED_ITEMS) return null

        val out = LinkedHashMap<String, PulseItem>()
        for (i in 0 until items.length()) {
            val obj = items.optJSONObject(i) ?: continue
            val item = parseFeedItem(obj) ?: continue
            if (!out.containsKey(item.id)) out[item.id] = item
        }
        return out.values.toList()
    }

    private fun parseFeedItem(obj: JSONObject): PulseItem? {
        val id = obj.optString("id", "").trim()
        if (!PulsePolicy.isValidContentId(id)) return null
        val category = PulseCategory.fromKey(obj.optString("category", "")) ?: return null
        val rawTitle = obj.optString("title", "")
        val rawBody = obj.optString("body", "")
        if (rawTitle.length > PulsePolicy.MAX_TITLE_LENGTH) return null
        if (rawBody.length > PulsePolicy.MAX_BODY_LENGTH) return null
        val title = PulsePolicy.cleanText(rawTitle)
        val body = PulsePolicy.cleanText(rawBody)
        if (title.isEmpty() || body.isEmpty()) return null
        val published = obj.optLong("published_at", -1L)
        if (published !in PulsePolicy.MIN_PUBLISHED_AT..PulsePolicy.MAX_PUBLISHED_AT) return null
        val rawUrl = if (obj.has("url") && !obj.isNull("url")) {
            obj.optString("url", "").trim()
        } else {
            ""
        }
        val url = when {
            rawUrl.isEmpty() -> null
            PulsePolicy.isSafeHttpsUrl(rawUrl) -> rawUrl
            else -> return null
        }
        return PulseItem(
            id = id,
            category = category,
            title = title,
            body = body,
            publishedAt = published,
            url = url,
        )
    }

    fun parseLatestRelease(
        raw: String,
        installedVersion: String,
        nowEpochSeconds: Long,
    ): PulseReleaseResult {
        if (raw.isBlank() || raw.toByteArray(Charsets.UTF_8).size > PulsePolicy.MAX_RESPONSE_BYTES) {
            return PulseReleaseResult.Invalid
        }
        val root = try {
            JSONObject(raw)
        } catch (_: Exception) {
            return PulseReleaseResult.Invalid
        }
        if (root.optBoolean("draft", false) || root.optBoolean("prerelease", false)) {
            return PulseReleaseResult.NoUpdate
        }
        val tag = root.optString("tag_name", "").trim()
        if (tag.isEmpty() || tag.length > 64 || !RELEASE_TAG_REGEX.matches(tag)) {
            return PulseReleaseResult.Invalid
        }
        // Only stable release tags may notify, even if the API flags were omitted or wrong.
        val remoteVersion = parseVersion(tag) ?: return PulseReleaseResult.Invalid
        if (remoteVersion.pre.isNotEmpty()) return PulseReleaseResult.NoUpdate
        val comparison = compareVersions(tag, installedVersion) ?: return PulseReleaseResult.Invalid
        if (comparison <= 0) return PulseReleaseResult.NoUpdate

        val htmlUrl = root.optString("html_url", "").trim()
        if (!PulsePolicy.isSafeHttpsUrl(htmlUrl)) return PulseReleaseResult.Invalid

        val publishedRaw = root.optString("published_at", "").trim()
            .ifEmpty { root.optString("created_at", "").trim() }
        val publishedAt = parseIsoTimestamp(publishedRaw) ?: nowEpochSeconds.coerceAtLeast(1L)
        val name = PulsePolicy.cleanText(root.optString("name", ""))
        val bodyText = PulsePolicy.cleanText(root.optString("body", ""))
        val description = when {
            bodyText.isNotEmpty() -> bodyText.take(PulsePolicy.MAX_BODY_LENGTH)
            name.isNotEmpty() -> name.take(PulsePolicy.MAX_BODY_LENGTH)
            else -> "A new Nuvora version is available for download."
        }
        return PulseReleaseResult.Update(
            PulseItem(
                id = "release:${tag.lowercase()}",
                category = PulseCategory.UPDATES,
                title = "Nuvora $tag is available".take(PulsePolicy.MAX_TITLE_LENGTH),
                body = description,
                publishedAt = publishedAt,
                url = htmlUrl,
            )
        )
    }

    private fun parseIsoTimestamp(raw: String): Long? {
        if (raw.isEmpty()) return null
        return try {
            OffsetDateTime.parse(raw).toEpochSecond()
        } catch (_: Exception) {
            null
        }
    }

    fun compareVersions(remote: String, installed: String): Int? {
        val r = parseVersion(remote) ?: return null
        val i = parseVersion(installed) ?: return null
        if (r.major != i.major) return r.major.compareTo(i.major)
        if (r.minor != i.minor) return r.minor.compareTo(i.minor)
        if (r.patch != i.patch) return r.patch.compareTo(i.patch)
        if (r.pre.isEmpty() && i.pre.isEmpty()) return 0
        if (r.pre.isEmpty()) return 1
        if (i.pre.isEmpty()) return -1
        val shared = minOf(r.pre.size, i.pre.size)
        for (index in 0 until shared) {
            val a = r.pre[index]
            val b = i.pre[index]
            if (a == b) continue
            val an = a.toLongOrNull()
            val bn = b.toLongOrNull()
            return when {
                an != null && bn != null -> an.compareTo(bn)
                an != null -> -1
                bn != null -> 1
                else -> a.compareTo(b)
            }
        }
        return r.pre.size.compareTo(i.pre.size)
    }

    private data class ParsedVersion(
        val major: Int,
        val minor: Int,
        val patch: Int,
        val pre: List<String>,
    )

    private fun parseVersion(raw: String): ParsedVersion? {
        val s = raw.trim().removePrefix("v").removePrefix("V").substringBefore('+')
        if (s.isEmpty()) return null
        val dash = s.indexOf('-')
        val core = if (dash >= 0) s.substring(0, dash) else s
        val pre = if (dash >= 0) s.substring(dash + 1) else ""
        val parts = core.split('.')
        if (parts.size != 3) return null
        val nums = ArrayList<Int>(3)
        for (part in parts) {
            val n = part.toIntOrNull() ?: return null
            if (n < 0) return null
            nums.add(n)
        }
        return ParsedVersion(
            major = nums[0],
            minor = nums[1],
            patch = nums[2],
            pre = if (pre.isEmpty()) emptyList() else pre.split('.'),
        )
    }
}
