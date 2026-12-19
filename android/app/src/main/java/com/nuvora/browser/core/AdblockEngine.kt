package com.nuvora.browser.core

/**
 * Thread-safe Nuvora Mobile Shields filter engine consuming the shared
 * `src/adblock/default_filters.txt` filter ruleset plus an optional, validated
 * on-device filter cache.
 *
 * Supported ABP / EasyList subset:
 * - Domain anchor rules (`||doubleclick.net^`)
 * - Domain + path rules (`||youtube.com/api/stats/ads`)
 * - `*` wildcards and `^` separator anchors in paths
 * - Exception allowlist rules (`@@||...`) including `$document` site allowlists
 * - Options: `$third-party`, `$~third-party`, `$domain=`, resource types
 *   (`$script`, `$image`, `$stylesheet`, `$xmlhttprequest`, `$subdocument`,
 *   `$media`, `$font`, `$popup`, ...), `$important`, `$match-case`
 * - Cosmetic rules (`##selector`, `domain##selector`, `domain#@#selector`,
 *   `$generichide`, `$elemhide`)
 *
 * Unsupported options/patterns are skipped rather than applied approximately, so a
 * filter we cannot evaluate can never accidentally block an essential resource.
 */
class AdblockEngine private constructor(
    private val blockedDomainsAll: Set<String>,
    private val blockedDomainsThirdParty: Set<String>,
    private val pathRulesByDomain: Map<String, List<NetworkRule>>,
    private val allowRulesByDomain: Map<String, List<NetworkRule>>,
    private val documentAllowDomains: Set<String>,
    private val genericHideDomains: Set<String>,
    private val elemHideDomains: Set<String>,
    private val cosmeticRules: List<CosmeticRule>,
    private val cosmeticExceptions: List<CosmeticException>,
    private val genericCosmeticSelectors: List<String>,
) {
    enum class ResourceType {
        DOCUMENT,
        SUBDOCUMENT,
        SCRIPT,
        IMAGE,
        STYLESHEET,
        OBJECT,
        XMLHTTPREQUEST,
        MEDIA,
        FONT,
        WEBSOCKET,
        PING,
        POPUP,
        OTHER,
    }

    private data class NetworkRule(
        val domain: String,
        val pathPattern: String,
        val pathWildcard: Boolean,
        val thirdPartyOnly: Boolean,
        val firstPartyOnly: Boolean,
        val matchCase: Boolean,
        val includeDomains: Set<String>,
        val excludeDomains: Set<String>,
        val includeTypes: Set<ResourceType>,
        val excludeTypes: Set<ResourceType>,
    )

    private data class CosmeticRule(
        val selector: String,
        val includeDomains: Set<String>,
        val excludeDomains: Set<String>,
        val generic: Boolean,
    )

    private data class CosmeticException(
        val selector: String,
        val includeDomains: Set<String>,
        val excludeDomains: Set<String>,
    )

    val genericCss: String = buildCssBlock(genericCosmeticSelectors)

    val networkRuleCount: Int
        get() = blockedDomainsAll.size +
            blockedDomainsThirdParty.size +
            pathRulesByDomain.values.sumOf { it.size } +
            allowRulesByDomain.values.sumOf { it.size }

    fun hasUsableRules(): Boolean = networkRuleCount > 0

    fun shouldBlock(
        requestUrl: String,
        pageUrl: String?,
        isMainFrame: Boolean = false,
        resourceType: ResourceType? = null,
    ): Boolean {
        if (isMainFrame) return false
        if (requestUrl.isBlank() || UrlPolicy.isInternal(requestUrl)) return false

        val reqParsed = UrlPolicy.parseHttpLikeUrl(requestUrl) ?: return false
        val reqHost = reqParsed.host
        val reqPathAndQuery = reqParsed.pathAndQuery

        val pageHost = pageUrl?.let { UrlPolicy.parseHttpLikeUrl(it)?.host }.orEmpty()
        if (pageHost.isNotEmpty() && matchesAnyDomain(pageHost, documentAllowDomains)) {
            return false
        }

        val isThirdParty = pageHost.isNotEmpty() && !isSameRegistrableSite(reqHost, pageHost)

        // One label walk: exceptions always win, so a matching block rule is only
        // recorded and all ancestor labels are still scanned for an exception.
        var blocked = false
        var cursor = reqHost
        while (true) {
            allowRulesByDomain[cursor]?.let { rules ->
                for (rule in rules) {
                    if (ruleMatches(rule, reqPathAndQuery, isThirdParty, pageHost, resourceType)) {
                        return false
                    }
                }
            }
            if (!blocked) {
                if (cursor in blockedDomainsAll ||
                    (isThirdParty && cursor in blockedDomainsThirdParty)
                ) {
                    blocked = true
                } else {
                    pathRulesByDomain[cursor]?.let { rules ->
                        for (rule in rules) {
                            if (ruleMatches(rule, reqPathAndQuery, isThirdParty, pageHost, resourceType)) {
                                blocked = true
                                break
                            }
                        }
                    }
                }
            }
            val dot = cursor.indexOf('.')
            if (dot < 0) break
            cursor = cursor.substring(dot + 1)
        }

        return blocked
    }

    fun shouldBlockPopup(popupUrl: String, openerUrl: String?): Boolean {
        if (popupUrl.isBlank()) return true
        return shouldBlock(
            requestUrl = popupUrl,
            pageUrl = openerUrl,
            isMainFrame = false,
            resourceType = ResourceType.POPUP,
        )
    }

    fun cosmeticCssForUrl(pageUrl: String): String {
        if (UrlPolicy.isInternal(pageUrl)) return ""
        val host = UrlPolicy.parseHttpLikeUrl(pageUrl)?.host ?: return genericCss
        if (matchesAnyDomain(host, elemHideDomains) || matchesAnyDomain(host, documentAllowDomains)) {
            return ""
        }

        val excludedSelectors = HashSet<String>()
        for (exception in cosmeticExceptions) {
            if (cosmeticMatches(exception.includeDomains, exception.excludeDomains, host)) {
                excludedSelectors.add(exception.selector)
            }
        }

        val selectors = LinkedHashSet<String>()
        if (!matchesAnyDomain(host, genericHideDomains)) {
            for (rule in cosmeticRules) {
                if (rule.generic &&
                    cosmeticMatches(emptySet(), rule.excludeDomains, host) &&
                    rule.selector !in excludedSelectors
                ) {
                    selectors.add(rule.selector)
                }
            }
        }
        for (rule in cosmeticRules) {
            if (!rule.generic &&
                cosmeticMatches(rule.includeDomains, rule.excludeDomains, host) &&
                rule.selector !in excludedSelectors
            ) {
                selectors.add(rule.selector)
            }
        }
        return buildCssBlock(selectors.toList())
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

    private fun ruleMatches(
        rule: NetworkRule,
        pathAndQuery: String,
        isThirdParty: Boolean,
        pageHost: String,
        resourceType: ResourceType?,
    ): Boolean {
        if (rule.thirdPartyOnly && !isThirdParty) return false
        if (rule.firstPartyOnly && isThirdParty) return false
        if (rule.includeDomains.isNotEmpty() &&
            (pageHost.isEmpty() || !matchesAnyDomain(pageHost, rule.includeDomains))
        ) {
            return false
        }
        if (rule.excludeDomains.isNotEmpty() && matchesAnyDomain(pageHost, rule.excludeDomains)) {
            return false
        }
        if (rule.includeTypes.isNotEmpty()) {
            // If the caller cannot classify the request, do not guess: skipping is safer
            // than applying a type-constrained rule to every resource.
            if (resourceType == null || resourceType !in rule.includeTypes) return false
        }
        if (resourceType != null && resourceType in rule.excludeTypes) return false
        return matchesPath(pathAndQuery, rule)
    }

    private fun matchesPath(pathAndQuery: String, rule: NetworkRule): Boolean {
        val pattern = rule.pathPattern
        if (pattern == "/" || pattern.isEmpty()) return true
        if (rule.pathWildcard) {
            return globPrefixMatches(pattern, pathAndQuery, ignoreCase = !rule.matchCase)
        }
        if (pattern.endsWith("^")) {
            val prefix = pattern.dropLast(1)
            if (prefix.isEmpty()) return true
            if (!pathAndQuery.startsWith(prefix, ignoreCase = !rule.matchCase)) return false
            if (pathAndQuery.length == prefix.length) return true
            return isSeparator(pathAndQuery[prefix.length])
        }
        return pathAndQuery.startsWith(pattern, ignoreCase = !rule.matchCase)
    }

    companion object {
        private val MULTI_PART_TLDS = setOf(
            "co.uk", "co.id", "co.jp", "co.kr", "co.in", "co.nz", "co.za", "co.il", "co.th",
            "com.au", "com.sg", "com.br", "com.mx", "com.tr", "com.tw", "com.hk", "com.ar",
            "com.co", "com.pe", "com.ph", "com.vn", "com.my", "com.pk", "com.sa", "com.eg",
            "com.ng", "com.ua", "com.pl", "com.ru", "com.cn", "com.es", "com.it", "com.de",
            "ac.id", "or.id", "go.id", "web.id", "sch.id", "net.id", "my.id", "biz.id",
            "github.io", "blogspot.com", "appspot.com", "pages.dev", "vercel.app", "netlify.app",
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
            val domain = ruleDomain.removePrefix("*.").trimEnd('.').lowercase()
            if (domain.isEmpty()) return false
            return host == domain || host.endsWith(".$domain")
        }

        private fun matchesAnyDomain(host: String, domains: Set<String>): Boolean {
            if (host.isEmpty() || domains.isEmpty()) return false
            var cursor = host
            while (true) {
                if (cursor in domains) return true
                val dot = cursor.indexOf('.')
                if (dot < 0) return false
                cursor = cursor.substring(dot + 1)
            }
        }

        private fun cosmeticMatches(
            includeDomains: Set<String>,
            excludeDomains: Set<String>,
            host: String,
        ): Boolean {
            if (excludeDomains.isNotEmpty() && matchesAnyDomain(host, excludeDomains)) return false
            if (includeDomains.isEmpty()) return true
            return matchesAnyDomain(host, includeDomains)
        }

        private fun isSeparator(c: Char): Boolean =
            !(c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9' || c == '_' || c == '-' || c == '.' || c == '%')

        private fun buildCssBlock(selectors: List<String>): String {
            if (selectors.isEmpty()) return ""
            val sb = StringBuilder()
            for (chunk in selectors.distinct().chunked(256)) {
                sb.append(chunk.joinToString(","))
                sb.append("{display:none!important}\n")
            }
            return sb.toString()
        }

        private fun normalizeDomain(raw: String): String =
            raw.trim().lowercase().removePrefix("*.").trimEnd('.')

        private fun parseDomains(raw: String, negateAll: Boolean): Pair<Set<String>, Set<String>> {
            val include = HashSet<String>()
            val exclude = HashSet<String>()
            for (part in raw.split('|')) {
                val value = part.trim()
                if (value.isEmpty()) continue
                val negative = negateAll xor value.startsWith("~")
                val domain = normalizeDomain(value.removePrefix("~"))
                if (domain.isEmpty()) continue
                if (negative) exclude.add(domain) else include.add(domain)
            }
            return include to exclude
        }

        private fun parseTypeOption(opt: String): ResourceType? = when (opt) {
            "script" -> ResourceType.SCRIPT
            "image" -> ResourceType.IMAGE
            "stylesheet", "css" -> ResourceType.STYLESHEET
            "object" -> ResourceType.OBJECT
            "xmlhttprequest", "xhr" -> ResourceType.XMLHTTPREQUEST
            "subdocument", "frame" -> ResourceType.SUBDOCUMENT
            "document", "doc" -> ResourceType.DOCUMENT
            "media" -> ResourceType.MEDIA
            "font" -> ResourceType.FONT
            "websocket" -> ResourceType.WEBSOCKET
            "ping", "beacon" -> ResourceType.PING
            "popup" -> ResourceType.POPUP
            "other" -> ResourceType.OTHER
            else -> null
        }

        /**
         * Matches a URL path prefix against an ABP-style path pattern. `*` consumes any
         * characters and `^` consumes one separator (or end of input). The match is
         * anchored at the start, because `||domain/path` rules are domain-anchored.
         */
        private fun globPrefixMatches(pattern: String, text: String, ignoreCase: Boolean): Boolean {
            var p = 0
            var t = 0
            var starP = -1
            var starT = -1
            while (t < text.length) {
                if (p == pattern.length) return true
                if (p < pattern.length) {
                    val pc = pattern[p]
                    when {
                        pc == '*' -> {
                            starP = p
                            starT = t
                            p++
                            continue
                        }
                        pc == '^' -> {
                            if (isSeparator(text[t])) {
                                p++
                                t++
                                continue
                            }
                        }
                        charEquals(pc, text[t], ignoreCase) -> {
                            p++
                            t++
                            continue
                        }
                    }
                }
                if (starP >= 0) {
                    p = starP + 1
                    starT++
                    t = starT
                    continue
                }
                return false
            }
            while (p < pattern.length && (pattern[p] == '*' || pattern[p] == '^')) p++
            return p == pattern.length
        }

        private fun charEquals(a: Char, b: Char, ignoreCase: Boolean): Boolean =
            if (ignoreCase) a.equals(b, ignoreCase = true) else a == b
        private fun parseNetworkRule(
            body: String,
            isException: Boolean,
        ): ParsedNetworkRule? {
            val dollarIdx = body.indexOf('$')
            val patternPart = (if (dollarIdx >= 0) body.substring(0, dollarIdx) else body).trim()
            val optionsPart = if (dollarIdx >= 0) body.substring(dollarIdx + 1) else ""
            if (!patternPart.startsWith("||")) return null

            var thirdPartyOnly = false
            var firstPartyOnly = false
            var matchCase = false
            var documentAllow = false
            var genericHide = false
            var elemHide = false
            var unsupported = false
            var badFilter = false
            val includeDomains = HashSet<String>()
            val excludeDomains = HashSet<String>()
            val includeTypes = HashSet<ResourceType>()
            val excludeTypes = HashSet<ResourceType>()

            for (rawOption in optionsPart.split(',')) {
                val option = rawOption.trim().lowercase()
                if (option.isEmpty()) continue
                when {
                    option == "third-party" -> thirdPartyOnly = true
                    option == "~third-party" || option == "first-party" -> firstPartyOnly = true
                    option == "important" -> Unit
                    option == "match-case" -> matchCase = true
                    option == "document" || option == "doc" -> includeTypes.add(ResourceType.DOCUMENT)
                    option == "popup" -> includeTypes.add(ResourceType.POPUP)
                    option == "all" -> includeTypes.addAll(ResourceType.entries)
                    option == "generichide" -> genericHide = true
                    option == "elemhide" -> elemHide = true
                    option == "badfilter" -> badFilter = true
                    option.startsWith("domain=") -> {
                        val (inc, exc) = parseDomains(option.substringAfter('='), negateAll = false)
                        includeDomains.addAll(inc)
                        excludeDomains.addAll(exc)
                    }
                    option.startsWith("~domain=") -> {
                        val (inc, exc) = parseDomains(option.substringAfter('='), negateAll = true)
                        includeDomains.addAll(inc)
                        excludeDomains.addAll(exc)
                    }
                    else -> {
                        val negative = option.startsWith("~")
                        val typeName = if (negative) option.substring(1) else option
                        val type = parseTypeOption(typeName)
                        if (type != null) {
                            if (negative) excludeTypes.add(type) else includeTypes.add(type)
                        } else {
                            // csp/redirect/removeparam/denyallow/rewrite/etc. cannot be
                            // enforced by WebView request interception. Skipping is safe.
                            unsupported = true
                        }
                    }
                }
            }
            if (unsupported || badFilter) return null
            if (!isException && (genericHide || elemHide)) return null

            val pattern = patternPart.removePrefix("||").trim()
            if (pattern.isEmpty()) return null
            val slashIdx = pattern.indexOf('/')
            val rawDomain = if (slashIdx >= 0) pattern.substring(0, slashIdx) else pattern
            val domain = normalizeDomain(rawDomain.trimEnd('^', '|'))
            if (domain.isEmpty() || domain.contains('*') || domain.contains('^') || domain.contains('|')) {
                return null
            }

            val rawPath = if (slashIdx >= 0) pattern.substring(slashIdx) else "/"
            if (rawPath.contains('|')) return null
            val pathPattern = if (rawPath.isEmpty()) "/" else rawPath
            val pathWildcard = pathPattern.contains('*') ||
                (pathPattern.contains('^') &&
                    !(pathPattern.endsWith("^") && pathPattern.count { it == '^' } == 1))

            if (isException && (genericHide || elemHide)) {
                return ParsedNetworkRule(
                    domain = domain,
                    rule = null,
                    documentAllow = false,
                    genericHide = genericHide,
                    elemHide = elemHide,
                )
            }
            if (isException && ResourceType.DOCUMENT in includeTypes && pathPattern == "/") {
                documentAllow = true
            }

            val rule = NetworkRule(
                domain = domain,
                pathPattern = pathPattern,
                pathWildcard = pathWildcard,
                thirdPartyOnly = thirdPartyOnly,
                firstPartyOnly = firstPartyOnly,
                matchCase = matchCase,
                includeDomains = includeDomains,
                excludeDomains = excludeDomains,
                includeTypes = includeTypes,
                excludeTypes = excludeTypes,
            )
            return ParsedNetworkRule(
                domain = domain,
                rule = rule,
                documentAllow = documentAllow,
                genericHide = false,
                elemHide = false,
            )
        }

        private data class ParsedNetworkRule(
            val domain: String,
            val rule: NetworkRule?,
            val documentAllow: Boolean,
            val genericHide: Boolean,
            val elemHide: Boolean,
        )

        private fun parseCosmeticRule(
            domainPart: String,
            selectorPart: String,
        ): Pair<Pair<Set<String>, Set<String>>, String>? {
            val selector = selectorPart.trim()
            if (selector.isEmpty()) return null
            if (selector.startsWith("+js(") || selector.startsWith("^")) return null
            if (selector.any { it == '{' || it == '}' || it == ';' || it == '@' }) return null
            val (include, exclude) = parseDomains(domainPart, negateAll = false)
            return (include to exclude) to selector
        }

        fun fromFilterList(rawText: String): AdblockEngine {
            val domainsAll = HashSet<String>()
            val domainsThirdParty = HashSet<String>()
            val pathRules = HashMap<String, MutableList<NetworkRule>>()
            val allowRules = HashMap<String, MutableList<NetworkRule>>()
            val documentAllowDomains = HashSet<String>()
            val genericHideDomains = HashSet<String>()
            val elemHideDomains = HashSet<String>()
            val cosmeticRules = ArrayList<CosmeticRule>()
            val cosmeticExceptions = ArrayList<CosmeticException>()
            val genericCosmetics = ArrayList<String>()

            for (rawLine in rawText.lineSequence()) {
                val line = rawLine.trim()
                if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) continue

                val cosmeticExceptionIdx = line.indexOf("#@#")
                if (cosmeticExceptionIdx >= 0) {
                    val parsed = parseCosmeticRule(
                        domainPart = line.substring(0, cosmeticExceptionIdx),
                        selectorPart = line.substring(cosmeticExceptionIdx + 3),
                    ) ?: continue
                    cosmeticExceptions.add(
                        CosmeticException(
                            selector = parsed.second,
                            includeDomains = parsed.first.first,
                            excludeDomains = parsed.first.second,
                        )
                    )
                    continue
                }

                val proceduralIdx = line.indexOf("#?#")
                if (proceduralIdx >= 0) continue

                val cosmeticIdx = line.indexOf("##")
                if (cosmeticIdx >= 0) {
                    val parsed = parseCosmeticRule(
                        domainPart = line.substring(0, cosmeticIdx),
                        selectorPart = line.substring(cosmeticIdx + 2),
                    ) ?: continue
                    val include = parsed.first.first
                    val exclude = parsed.first.second
                    val selector = parsed.second
                    cosmeticRules.add(
                        CosmeticRule(
                            selector = selector,
                            includeDomains = include,
                            excludeDomains = exclude,
                            generic = include.isEmpty(),
                        )
                    )
                    if (include.isEmpty()) genericCosmetics.add(selector)
                    continue
                }

                val isException = line.startsWith("@@")
                val body = if (isException) line.removePrefix("@@") else line
                val parsed = parseNetworkRule(body, isException) ?: continue

                if (parsed.documentAllow && parsed.domain.isNotEmpty()) {
                    documentAllowDomains.add(parsed.domain)
                    continue
                }
                if (parsed.genericHide || parsed.elemHide) {
                    if (parsed.domain.isNotEmpty()) {
                        if (parsed.genericHide) genericHideDomains.add(parsed.domain)
                        if (parsed.elemHide) elemHideDomains.add(parsed.domain)
                    }
                    continue
                }

                val rule = parsed.rule ?: continue
                if (isException) {
                    allowRules.getOrPut(parsed.domain) { ArrayList() }.add(rule)
                } else if (rule.pathPattern == "/" &&
                    rule.includeTypes.isEmpty() &&
                    rule.excludeTypes.isEmpty() &&
                    rule.includeDomains.isEmpty() &&
                    rule.excludeDomains.isEmpty() &&
                    !rule.firstPartyOnly
                ) {
                    if (rule.thirdPartyOnly) {
                        domainsThirdParty.add(parsed.domain)
                    } else {
                        domainsAll.add(parsed.domain)
                    }
                } else {
                    pathRules.getOrPut(parsed.domain) { ArrayList() }.add(rule)
                }
            }

            return AdblockEngine(
                blockedDomainsAll = domainsAll,
                blockedDomainsThirdParty = domainsThirdParty,
                pathRulesByDomain = pathRules,
                allowRulesByDomain = allowRules,
                documentAllowDomains = documentAllowDomains,
                genericHideDomains = genericHideDomains,
                elemHideDomains = elemHideDomains,
                cosmeticRules = cosmeticRules,
                cosmeticExceptions = cosmeticExceptions,
                genericCosmeticSelectors = genericCosmetics,
            )
        }
    }
}
