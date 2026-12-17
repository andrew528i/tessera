package dev.panzer.tessera.autofill

import android.content.Context
import dev.panzer.tessera.R
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import uniffi.tessera.Entry
import uniffi.tessera.Kind

data class Target(val domain: String?, val packageName: String?, val viaApp: Boolean = false)

data class MatchResult(val title: String?, val reason: String, val related: Int)

object Matcher {
    private const val EXACT = 100
    private const val PAGE = 90
    private const val SAME_SITE = 80
    private const val APP = 60
    private val secondLevel = setOf("co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go")
    private val sharedHosting = setOf(
        "github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev", "herokuapp.com", "blogspot.com",
        "web.app", "firebaseapp.com", "azurewebsites.net", "cloudfront.net", "appspot.com", "onrender.com",
        "fly.dev", "notion.site", "surge.sh", "glitch.me",
    )
    private val noise = setOf("com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google")

    private val address = Regex("""^[\d.]+(:\d+)?$|^\[?[0-9a-f:]+]?(:\d+)?$""")

    fun base(host: String): String {
        if (address.matches(host)) return host
        val labels = host.lowercase().trim('.').split('.').filter { it.isNotEmpty() }
        if (labels.size <= 2) return labels.joinToString(".")
        val suffix = labels.takeLast(2).joinToString(".")
        val keep = when {
            suffix in sharedHosting -> 3
            labels.last().length == 2 && labels[labels.size - 2] in secondLevel -> 3
            else -> 2
        }
        return labels.takeLast(keep).joinToString(".")
    }

    fun tokens(packageName: String?): List<String> =
        packageName?.lowercase()?.split('.')?.filter { it.length >= 2 && it !in noise }.orEmpty()

    fun appToken(host: String): String = base(host).substringBefore('.')

    private fun hosts(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filterNot { it.startsWith("androidapp://") }.map { Search.host(it) }.filter { it.isNotEmpty() }

    private fun apps(entry: Entry): List<String> =
        entry.urls.map { it.trim().lowercase() }.filter { it.startsWith("androidapp://") }

    fun score(entry: Entry, target: Target): Int {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return 0
        val aliases = apps(entry)
        val found = hosts(entry)
        val domain = target.domain?.lowercase()?.removePrefix("www.")?.takeIf { !target.viaApp }
        if (domain != null) {
            return when {
                found.any { it == domain } -> EXACT
                found.any { base(it) == base(domain) } -> SAME_SITE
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
            page != null && found.any { it == page } -> PAGE
            named -> 40
            else -> 0
        }
    }

    fun sameSite(entry: Entry, target: Target): Boolean = score(entry, target) >= SAME_SITE

    fun belongs(entry: Entry, target: Target): Boolean {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return false
        val packageName = target.packageName?.lowercase()
        if (packageName != null && apps(entry).any { it == "androidapp://$packageName" }) return true
        val domain = target.domain?.lowercase()?.removePrefix("www.")
        if (domain != null) return hosts(entry).any { base(it) == base(domain) }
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
