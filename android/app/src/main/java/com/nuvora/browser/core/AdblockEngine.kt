package com.nuvora.browser.core

/**
 * Thread-safe Nuvora Mobile Shields filter engine consuming the shared
 * `src/adblock/default_filters.txt` filter ruleset.
 *
 * Supports:
 * - ABP / EasyList domain anchor rules (`||doubleclick.net^`)
 * - `$third-party` option scoping (`||google-analytics.com^$third-party`)
 * - Domain + path prefix rules (`||youtube.com/api/stats/ads`)
 * - Exception allowlist rules (`@@||...`)
 * - Domain-specific cosmetic rules (`youtube.com##...`, `m.youtube.com##...`)
 * - Universal generic cosmetic CSS rules (`##.adsbygoogle`)
 */
class AdblockEngine private constructor(
    private val blockedDomainsAll: Set<String>,
    private val blockedDomainsThirdParty: Set<String>,
    private val pathRules: List<PathRule>,
    private val allowRules: List<PathRule>,
    private val domainCosmeticSelectors: Map<String, List<String>>,
    private val genericCosmeticSelectors: List<String>,
) {
    private data class PathRule(
        val domain: String,
        val pathPrefix: String,
        val thirdPartyOnly: Boolean,
    )

    val genericCss: String = buildCssBlock(genericCosmeticSelectors)

    fun shouldBlock(
        requestUrl: String,
        pageUrl: String?,
        isMainFrame: Boolean = false,
    ): Boolean {
        if (isMainFrame) return false
        if (requestUrl.isBlank() || UrlPolicy.isInternal(requestUrl)) return false

        val reqParsed = UrlPolicy.parseHttpLikeUrl(requestUrl) ?: return false
        val reqHost = reqParsed.host
        val reqPathAndQuery = reqParsed.pathAndQuery

        val pageHost = pageUrl?.let { UrlPolicy.parseHttpLikeUrl(it)?.host }.orEmpty()

        val isThirdParty = pageHost.isNotEmpty() && !isSameRegistrableSite(reqHost, pageHost)

        // 1. Check exception rules first (`@@||...`)
        for (allow in allowRules) {
            if (matchesDomain(reqHost, allow.domain) &&
                reqPathAndQuery.startsWith(allow.pathPrefix) &&
                (!allow.thirdPartyOnly || isThirdParty)
            ) {
                return false
            }
        }

        // 2. Fast O(k) domain suffix lookup across host labels
        var cursor = reqHost
        while (true) {
            if (cursor in blockedDomainsAll) return true
            if (isThirdParty && cursor in blockedDomainsThirdParty) return true
            val dot = cursor.indexOf('.')
            if (dot < 0) break
            cursor = cursor.substring(dot + 1)
        }

        // 3. Domain + path prefix rules (e.g. `||youtube.com/api/stats/ads`)
        for (rule in pathRules) {
            if ((!rule.thirdPartyOnly || isThirdParty) &&
                matchesDomain(reqHost, rule.domain) &&
                reqPathAndQuery.startsWith(rule.pathPrefix)
            ) {
                return true
            }
        }

        return false
    }

    fun shouldBlockPopup(popupUrl: String, openerUrl: String?): Boolean {
        if (popupUrl.isBlank()) return true
        return shouldBlock(popupUrl, openerUrl, isMainFrame = false)
    }

    fun cosmeticCssForUrl(pageUrl: String): String {
        if (UrlPolicy.isInternal(pageUrl)) return ""
        val host = UrlPolicy.parseHttpLikeUrl(pageUrl)?.host ?: return genericCss

        val domainSpecific = ArrayList<String>()
        var cursor = host
        while (true) {
            domainCosmeticSelectors[cursor]?.let { domainSpecific.addAll(it) }
            val dot = cursor.indexOf('.')
            if (dot < 0) break
            cursor = cursor.substring(dot + 1)
        }

        if (domainSpecific.isEmpty()) return genericCss
        return buildString {
            append(genericCss)
            append(buildCssBlock(domainSpecific))
        }
    }

    fun buildShieldInjectionScript(pageUrl: String, shieldsEnabled: Boolean): String {
        if (UrlPolicy.isInternal(pageUrl)) return ""
        if (!shieldsEnabled) {
            return """
                (function(){
                  try {
                    var el = document.getElementById('nv-mobile-cosmetic');
                    if (el) el.remove();
                  } catch (_) {}
                })();
            """.trimIndent()
        }
        val css = cosmeticCssForUrl(pageUrl)
        if (css.isEmpty()) return ""
        val escapedCss = org.json.JSONObject.quote(css)
        return """
            (function(){
              try {
                var css = $escapedCss;
                var root = document.head || document.documentElement;
                if (!root) return;
                var el = document.getElementById('nv-mobile-cosmetic');
                if (!el) {
                  el = document.createElement('style');
                  el.id = 'nv-mobile-cosmetic';
                  root.appendChild(el);
                }
                if (el.textContent !== css) el.textContent = css;
              } catch (_) {}
            })();
        """.trimIndent()
    }

    companion object {
        private val MULTI_PART_TLDS = setOf(
            "co.uk", "co.id", "co.jp", "co.kr", "com.au", "com.sg", "com.br", "ac.id", "or.id", "go.id"
        )

        private fun registrableDomain(host: String): String {
            val parts = host.split('.')
            if (parts.size <= 2) return host
            val lastTwo = "${parts[parts.size - 2]}.${parts[parts.size - 1]}"
            return if (lastTwo in MULTI_PART_TLDS && parts.size >= 3) {
                "${parts[parts.size - 3]}.$lastTwo"
            } else {
                lastTwo
            }
        }

        internal fun isSameRegistrableSite(hostA: String, hostB: String): Boolean {
            if (hostA == hostB) return true
            return registrableDomain(hostA) == registrableDomain(hostB)
        }

        private fun matchesDomain(host: String, ruleDomain: String): Boolean {
            return host == ruleDomain || host.endsWith(".$ruleDomain")
        }

        private fun buildCssBlock(selectors: List<String>): String {
            if (selectors.isEmpty()) return ""
            val sb = StringBuilder()
            for (chunk in selectors.distinct().chunked(256)) {
                sb.append(chunk.joinToString(","))
                sb.append("{display:none!important}\n")
            }
            return sb.toString()
        }

        fun fromFilterList(rawText: String): AdblockEngine {
            val domainsAll = HashSet<String>()
            val domainsThirdParty = HashSet<String>()
            val pathRules = ArrayList<PathRule>()
            val allowRules = ArrayList<PathRule>()
            val domainCosmetics = HashMap<String, MutableList<String>>()
            val genericCosmetics = ArrayList<String>()

            for (rawLine in rawText.lineSequence()) {
                val line = rawLine.trim()
                if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) continue

                // Cosmetic filter rule (`##selector` or `domain.com##selector`)
                val cosmeticIdx = line.indexOf("##")
                if (cosmeticIdx >= 0 && !line.contains("#@#")) {
                    val domainPart = line.substring(0, cosmeticIdx).trim().lowercase()
                    val selector = line.substring(cosmeticIdx + 2).trim()
                    if (selector.isEmpty()) continue
                    if (domainPart.isEmpty()) {
                        genericCosmetics.add(selector)
                    } else {
                        for (d in domainPart.split(',')) {
                            val cleanD = d.trim().removePrefix("~")
                            if (cleanD.isNotEmpty() && !d.trim().startsWith("~")) {
                                domainCosmetics.getOrPut(cleanD) { ArrayList() }.add(selector)
                            }
                        }
                    }
                    continue
                }

                val isException = line.startsWith("@@")
                val body = if (isException) line.removePrefix("@@") else line
                if (!body.startsWith("||")) continue

                val dollarIdx = body.indexOf('$')
                val patternPart = (if (dollarIdx >= 0) body.substring(2, dollarIdx) else body.substring(2)).trim()
                val optionsPart = if (dollarIdx >= 0) body.substring(dollarIdx + 1).lowercase() else ""
                val thirdPartyOnly = optionsPart.split(',').any { it.trim() == "third-party" }

                // Skip wildcard mid-host patterns we don't naively match (`connect.facebook.net/*/fbevents.js` -> convert cleanly to prefix before `*`)
                val cleanPattern = patternPart.substringBefore('*').trimEnd('^')
                if (cleanPattern.isEmpty()) continue

                val slashIdx = cleanPattern.indexOf('/')
                if (slashIdx < 0) {
                    val domain = cleanPattern.lowercase().trimEnd('.')
                    if (domain.isEmpty() || domain.contains('^')) continue
                    if (isException) {
                        allowRules.add(PathRule(domain, "/", thirdPartyOnly))
                    } else if (thirdPartyOnly) {
                        domainsThirdParty.add(domain)
                    } else {
                        domainsAll.add(domain)
                    }
                } else {
                    val domain = cleanPattern.substring(0, slashIdx).lowercase().trimEnd('^', '.')
                    val pathPrefix = cleanPattern.substring(slashIdx)
                    if (domain.isEmpty() || pathPrefix.isEmpty()) continue
                    val rule = PathRule(domain, pathPrefix, thirdPartyOnly)
                    if (isException) {
                        allowRules.add(rule)
                    } else {
                        pathRules.add(rule)
                    }
                }
            }

            return AdblockEngine(
                blockedDomainsAll = domainsAll,
                blockedDomainsThirdParty = domainsThirdParty,
                pathRules = pathRules,
                allowRules = allowRules,
                domainCosmeticSelectors = domainCosmetics,
                genericCosmeticSelectors = genericCosmetics,
            )
        }
    }
}
