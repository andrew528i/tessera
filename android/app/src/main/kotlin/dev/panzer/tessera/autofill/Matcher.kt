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
import uniffi.tessera.siteBase
import uniffi.tessera.siteSame as hostSame

data class Target(val domain: String?, val packageName: String?, val viaApp: Boolean = false)

data class MatchResult(val id: String?, val title: String?, val reason: String, val related: Int)

object Matcher {
    private const val EXACT = 100
    private const val PAGE = 90
    private const val LINKED = 85
    private const val SAME_SITE = 80
    private const val APP = 60
    private val noise = setOf("com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google")
    private val none: (String) -> Collection<String> = { emptyList() }

    fun base(host: String): String = siteBase(host)

    fun tokens(packageName: String?): List<String> =
        packageName?.lowercase()?.split('.')?.filter { it.length >= 2 && it !in noise }.orEmpty()

    fun appToken(host: String): String = base(host).substringBefore('.')

    private fun hosts(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filterNot { it.startsWith("androidapp://") }.map { Search.host(it) }.filter { it.isNotEmpty() }

    private fun apps(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filter { it.startsWith("androidapp://") }

    private fun packages(entry: Entry): List<String> = apps(entry).map { it.removePrefix("androidapp://") }

    fun score(entry: Entry, target: Target, verified: (String) -> Collection<String> = none): Int {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return 0
        val aliases = apps(entry)
        val found = hosts(entry)
        val domain = target.domain?.lowercase()?.removePrefix("www.")?.takeIf { !target.viaApp }
        if (domain != null) {
            return when {
                found.any { it == domain } -> EXACT
                found.any { hostSame(it, domain) } -> SAME_SITE
                packages(entry).any { pkg -> verified(pkg).any { hostSame(it, domain) } } -> LINKED
                else -> 0
            }
        }
        val packageName = target.packageName?.lowercase() ?: return 0
        val page = target.domain?.lowercase()?.removePrefix("www.")?.takeIf { target.viaApp }
        if (aliases.any { it == "androidapp://$packageName" }) return if (page != null && found.any { it == page }) EXACT + 10 else EXACT
        val names = tokens(packageName)
        val named = entry.title.lowercase().replace(" ", "") in names
        return when {
            found.any { appToken(it) in names } -> APP
            page != null && packages(entry).any { pkg -> verified(pkg).any { hostSame(it, page) } } -> LINKED
            page != null && found.any { it == page } -> PAGE
            named -> 40
            else -> 0
        }
    }

    fun sameSite(entry: Entry, target: Target): Boolean = score(entry, target) >= SAME_SITE

    fun belongs(entry: Entry, target: Target, verified: (String) -> Collection<String> = none): Boolean {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return false
        val packageName = target.packageName?.lowercase()
        if (packageName != null && apps(entry).any { it == "androidapp://$packageName" }) return true
        val domain = target.domain?.lowercase()?.removePrefix("www.")
        if (domain != null) {
            if (hosts(entry).any { hostSame(it, domain) }) return true
            return packages(entry).any { pkg -> verified(pkg).any { hostSame(it, domain) } }
        }
        if (packageName == null) return false
        val names = tokens(packageName)
        return hosts(entry).any { appToken(it) in names }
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

    fun title(context: Context, target: Target): String {
        val app = target.packageName?.takeIf { target.domain == null }?.let { name ->
            runCatching { context.packageManager.getApplicationLabel(context.packageManager.getApplicationInfo(name, 0)).toString() }.getOrNull()
        }
        return app?.trim()?.takeIf { it.isNotEmpty() && it != target.packageName } ?: named(target) ?: context.getString(R.string.kind_login)
    }

    fun title(target: Target): String = named(target) ?: "Login"

    private fun named(target: Target): String? = target.domain?.removePrefix("www.")?.let { base(it).substringBefore('.').replaceFirstChar(Char::uppercase) }
        ?: target.packageName?.split('.')?.firstOrNull { it.length > 2 && it !in noise }?.replaceFirstChar(Char::uppercase)

    fun url(target: Target): String = listOfNotNull(
        target.domain?.let { "https://${it.removePrefix("www.")}" },
        target.packageName?.takeIf { target.domain == null || target.viaApp }?.let { "androidapp://$it" },
    ).joinToString("\n")
}
