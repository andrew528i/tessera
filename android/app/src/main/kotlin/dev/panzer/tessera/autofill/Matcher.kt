package dev.panzer.tessera.autofill

import dev.panzer.tessera.data.Search
import uniffi.tessera.Entry
import uniffi.tessera.Kind

data class Target(val domain: String?, val packageName: String?)

object Matcher {
    private val secondLevel = setOf("co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go")
    private val noise = setOf("com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google")

    fun base(host: String): String {
        val labels = host.lowercase().trim('.').split('.').filter { it.isNotEmpty() }
        if (labels.size <= 2) return labels.joinToString(".")
        val keep = if (labels.last().length == 2 && labels[labels.size - 2] in secondLevel) 3 else 2
        return labels.takeLast(keep).joinToString(".")
    }

    fun score(entry: Entry, target: Target): Int {
        if (entry.kind != Kind.LOGIN || entry.trashed != null) return 0
        val urls = entry.urls.map { it.trim().lowercase() }
        val hosts = urls.filterNot { it.startsWith("androidapp://") }.map { Search.host(it) }.filter { it.isNotEmpty() }
        val domain = target.domain?.lowercase()?.removePrefix("www.")
        if (domain != null) {
            return when {
                hosts.any { it == domain } -> 100
                hosts.any { base(it) == base(domain) } -> 80
                else -> 0
            }
        }
        val packageName = target.packageName?.lowercase() ?: return 0
        if (urls.any { it == "androidapp://$packageName" }) return 100
        val tokens = packageName.split('.').filter { it.length > 2 && it !in noise }
        return when {
            hosts.any { host -> base(host).substringBefore('.') in tokens } -> 60
            entry.title.lowercase().replace(" ", "") in tokens -> 40
            else -> 0
        }
    }

    fun rank(entries: List<Entry>, target: Target): List<Entry> = entries
        .map { it to score(it, target) }
        .filter { it.second > 0 }
        .sortedWith(compareBy({ -it.second }, { it.first.title.lowercase() }))
        .map { it.first }

    fun title(target: Target): String = target.domain?.removePrefix("www.")?.let { base(it).substringBefore('.').replaceFirstChar(Char::uppercase) }
        ?: target.packageName?.split('.')?.firstOrNull { it.length > 2 && it !in noise }?.replaceFirstChar(Char::uppercase)
        ?: "Login"

    fun url(target: Target): String = target.domain?.let { "https://${it.removePrefix("www.")}" } ?: "androidapp://${target.packageName}"
}
