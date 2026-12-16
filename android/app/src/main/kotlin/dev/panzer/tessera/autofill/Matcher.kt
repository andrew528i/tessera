package dev.panzer.tessera.autofill

import android.content.Context
import dev.panzer.tessera.R
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import uniffi.tessera.Entry
import uniffi.tessera.Kind

data class Target(val domain: String?, val packageName: String?, val viaApp: Boolean = false)

object Matcher {
    private const val EXACT = 100
    private const val SAME_SITE = 80
    private val secondLevel = setOf("co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go")
    private val noise = setOf("com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google")

    private val address = Regex("""^[\d.]+(:\d+)?$|^\[?[0-9a-f:]+]?(:\d+)?$""")

    fun base(host: String): String {
        if (address.matches(host)) return host
        val labels = host.lowercase().trim('.').split('.').filter { it.isNotEmpty() }
        if (labels.size <= 2) return labels.joinToString(".")
        val keep = if (labels.last().length == 2 && labels[labels.size - 2] in secondLevel) 3 else 2
        return labels.takeLast(keep).joinToString(".")
    }

    fun score(entry: Entry, target: Target): Int {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return 0
        val urls = entry.urls.map { it.trim().lowercase() }
        val hosts = urls.filterNot { it.startsWith("androidapp://") }.map { Search.host(it) }.filter { it.isNotEmpty() }
        val domain = target.domain?.lowercase()?.removePrefix("www.")?.takeIf { !target.viaApp }
        if (domain != null) {
            return when {
                hosts.any { it == domain } -> EXACT
                hosts.any { base(it) == base(domain) } -> SAME_SITE
                else -> 0
            }
        }
        val packageName = target.packageName?.lowercase() ?: return 0
        val page = target.domain?.lowercase()?.removePrefix("www.")?.takeIf { target.viaApp }
        if (urls.any { it == "androidapp://$packageName" }) return if (page != null && hosts.any { it == page }) EXACT + 10 else EXACT
        val tokens = packageName.split('.').filter { it.length >= 2 && it !in noise }
        return when {
            hosts.any { host -> base(host).substringBefore('.') in tokens } -> 60
            entry.title.lowercase().replace(" ", "") in tokens -> 40
            page != null && hosts.any { it == page } -> 30
            else -> 0
        }
    }

    fun exact(entry: Entry, target: Target): Boolean = score(entry, target) >= EXACT

    fun sameSite(entry: Entry, target: Target): Boolean = score(entry, target) >= SAME_SITE

    fun hinted(entries: List<Entry>, target: Target): List<Entry> =
        if (target.viaApp) (rank(entries, target) + rank(entries, target.copy(viaApp = false))).distinctBy { it.id } else rank(entries, target)

    fun offered(entries: List<Entry>, target: Target, codesOnly: Boolean, earlier: String?, recent: RecentLogins.Recent?, network: String?): List<Entry> {
        val picked = recent?.entryId?.let { id -> entries.firstOrNull { it.id == id && it.kind == Kind.LOGIN && it.trashed == null } }
        val ranked = (listOfNotNull(picked) + rank(entries, target)).distinctBy { it.id }.filter { !codesOnly || it.hasTotp }
        fun same(entry: Entry, name: String?) = name != null && entry.username.equals(name.trim(), ignoreCase = true)
        val chosen = ranked.filter { same(it, earlier) }
        if (chosen.isNotEmpty()) return chosen
        fun ours(entry: Entry) = network != null && (Networks.matches(entry, network) || entry.title.equals(Networks.title(network), ignoreCase = true))
        return ranked.sortedWith(compareByDescending<Entry> { ours(it) }.thenByDescending { it.id == picked?.id }.thenByDescending { same(it, recent?.username) })
    }

    fun rank(entries: List<Entry>, target: Target): List<Entry> = entries
        .map { it to score(it, target) }
        .filter { it.second > 0 }
        .sortedWith(compareBy<Pair<Entry, Int>> { -it.second }.thenByDescending { it.first.used ?: 0uL }.thenBy { it.first.title.lowercase() })
        .map { it.first }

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
