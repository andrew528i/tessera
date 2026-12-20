package dev.panzer.tessera.autofill

import android.content.Context
import android.content.pm.verify.domain.DomainVerificationManager
import android.content.pm.verify.domain.DomainVerificationUserState
import android.os.Build
import dev.panzer.tessera.R
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import uniffi.tessera.Entry
import uniffi.tessera.Kind
import uniffi.tessera.VerifiedHosts
import uniffi.tessera.matchAppToken
import uniffi.tessera.matchBelongs
import uniffi.tessera.matchScore
import uniffi.tessera.matchTokens
import uniffi.tessera.siteBase
import uniffi.tessera.siteSame as hostSame

data class Target(val domain: String?, val packageName: String?, val viaApp: Boolean = false)

data class MatchResult(val id: String?, val title: String?, val reason: String, val related: Int, val choice: Boolean = false)

object Matcher {
    private const val SAME_SITE = 80
    private val noise = setOf("com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google")
    private val none: (String) -> Collection<String> = { emptyList() }

    fun base(host: String): String = siteBase(host)

    fun tokens(packageName: String?): List<String> = if (packageName == null) emptyList() else matchTokens(packageName)

    fun appToken(host: String): String = matchAppToken(host)

    private fun hosts(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filterNot { it.startsWith("androidapp://") }.map { Search.host(it) }.filter { it.isNotEmpty() }

    private fun apps(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filter { it.startsWith("androidapp://") }

    private fun packages(entry: Entry): List<String> = apps(entry).map { it.removePrefix("androidapp://") }

    private fun verifiedFor(entry: Entry, verified: (String) -> Collection<String>): List<VerifiedHosts> =
        packages(entry).distinct().map { pkg -> VerifiedHosts(pkg, verified(pkg).toList()) }

    fun score(entry: Entry, target: Target, verified: (String) -> Collection<String> = none): Int {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return 0
        return matchScore(entry.title, entry.urls, target.domain, target.packageName, target.viaApp, verifiedFor(entry, verified))
    }

    fun sameSite(entry: Entry, target: Target): Boolean = score(entry, target) >= SAME_SITE

    fun belongs(entry: Entry, target: Target, verified: (String) -> Collection<String> = none): Boolean {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return false
        return matchBelongs(entry.urls, target.domain, target.packageName, target.viaApp, verifiedFor(entry, verified))
    }

    fun linkable(entry: Entry, target: Target): Boolean {
        if (target.domain != null || target.packageName == null) return false
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return false
        val found = hosts(entry)
        if (found.isEmpty()) return true
        val names = tokens(target.packageName)
        return found.any { appToken(it) in names }
    }

    fun packagesFor(domain: String, packages: Collection<String>): List<String> {
        val token = base(domain.lowercase().removePrefix("www.")).substringBefore('.')
        return packages.filter { token in tokens(it) }
    }

    fun hinted(entries: List<Entry>, target: Target, verified: (String) -> Collection<String> = none): List<Entry> =
        if (target.viaApp) (rank(entries, target, verified) + rank(entries, target.copy(viaApp = false), verified)).distinctBy { it.id } else rank(entries, target, verified)

    fun offered(entries: List<Entry>, target: Target, codesOnly: Boolean, earlier: String?, recent: RecentLogins.Recent?, network: String?, verified: (String) -> Collection<String> = none): List<Entry> {
        val picked = recent?.entryId?.let { id -> entries.firstOrNull { it.id == id && it.kind == Kind.LOGIN && it.trashed == null } }
        val ranked = (listOfNotNull(picked) + rank(entries, target, verified)).distinctBy { it.id }.filter { !codesOnly || it.hasTotp }
        fun same(entry: Entry, name: String?) = name != null && entry.username.equals(name.trim(), ignoreCase = true)
        val chosen = ranked.filter { same(it, earlier) }
        if (chosen.isNotEmpty()) return chosen
        fun ours(entry: Entry) = network != null && (Networks.matches(entry, network) || entry.title.equals(Networks.title(network), ignoreCase = true))
        return ranked.sortedWith(compareByDescending<Entry> { ours(it) }.thenByDescending { it.id == picked?.id }.thenByDescending { same(it, recent?.username) })
    }

    fun rank(entries: List<Entry>, target: Target, verified: (String) -> Collection<String> = none): List<Entry> = entries
        .map { it to score(it, target, verified) }
        .filter { it.second > 0 }
        .sortedWith(compareBy<Pair<Entry, Int>> { -it.second }.thenByDescending { it.first.used ?: 0uL }.thenBy { it.first.title.lowercase() })
        .map { it.first }

    fun verifiedHosts(context: Context, packageName: String, cache: MutableMap<String, List<String>> = mutableMapOf()): List<String> {
        cache[packageName]?.let { return it }
        val hosts = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) runCatching {
            val manager = context.getSystemService(DomainVerificationManager::class.java) ?: return@runCatching emptyList()
            val state = manager.getDomainVerificationUserState(packageName) ?: return@runCatching emptyList()
            state.hostToStateMap.filterValues {
                it == DomainVerificationUserState.DOMAIN_STATE_VERIFIED || it == DomainVerificationUserState.DOMAIN_STATE_SELECTED
            }.keys.toList()
        }.getOrDefault(emptyList()) else emptyList()
        cache[packageName] = hosts
        return hosts
    }

    fun label(context: Context, packageName: String?): String? {
        val name = packageName?.takeIf { it.isNotBlank() } ?: return null
        return runCatching { context.packageManager.getApplicationLabel(context.packageManager.getApplicationInfo(name, 0)).toString() }.getOrNull()
            ?.trim()?.takeIf { it.isNotEmpty() && it != name }
    }

    fun title(context: Context, target: Target): String {
        val packageName = target.packageName
        if (packageName != null && !Browsers.isBrowser(context, packageName)) {
            label(context, packageName)?.let { return it }
            named(target)?.let { return it }
        }
        val domain = target.domain ?: packageName?.takeIf { Browsers.isBrowser(context, it) }?.let { BrowserDomains.recent(it) }
        val site = domain?.removePrefix("www.")?.let { base(it).substringBefore('.').replaceFirstChar(Char::uppercase) }
        return site ?: context.getString(R.string.kind_login)
    }

    fun title(target: Target): String = named(target) ?: "Login"

    fun websites(context: Context, target: Target): List<String> {
        val domain = target.domain ?: target.packageName?.takeIf { Browsers.isBrowser(context, it) }?.let { BrowserDomains.recent(it) }
        val packageName = target.packageName
        if (domain != null && (packageName == null || Browsers.isBrowser(context, packageName))) {
            return listOf("https://${domain.removePrefix("www.")}")
        }
        if (packageName != null) return listOf("androidapp://$packageName")
        return listOfNotNull(domain?.let { "https://${it.removePrefix("www.")}" })
    }

    private fun named(target: Target): String? = target.domain?.removePrefix("www.")?.let { base(it).substringBefore('.').replaceFirstChar(Char::uppercase) }
        ?: target.packageName?.split('.')?.firstOrNull { it.length > 2 && it !in noise }?.replaceFirstChar(Char::uppercase)

    fun url(target: Target): String = listOfNotNull(
        target.domain?.let { "https://${it.removePrefix("www.")}" },
        target.packageName?.takeIf { target.domain == null || target.viaApp }?.let { "androidapp://$it" },
    ).joinToString("\n")
}
