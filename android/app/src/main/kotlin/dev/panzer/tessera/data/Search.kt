package dev.panzer.tessera.data

import uniffi.tessera.Entry
import uniffi.tessera.Tag

sealed interface GroupFilter {
    data object All : GroupFilter
    data object Ungrouped : GroupFilter
    data class Group(val id: String) : GroupFilter
}

object Search {
    const val RECENT_MILLIS = 30L * 24 * 60 * 60 * 1000
    private const val APP_SCHEME = "androidapp://"

    fun touched(entry: Entry, now: Long): Long {
        val last = maxOf(entry.used ?: 0uL, entry.modified).toLong()
        return if (now - last < RECENT_MILLIS) last else 0
    }

    fun byUse(now: Long = System.currentTimeMillis()): Comparator<Entry> =
        compareByDescending<Entry> { touched(it, now) }.thenBy { it.title.lowercase() }

    fun filter(
        entries: List<Entry>,
        query: String,
        group: GroupFilter,
        tag: Tag? = null,
        now: Long = System.currentTimeMillis(),
        label: (Tag) -> String? = { null },
    ): List<Entry> {
        val inGroup = entries.filter {
            val grouped = when (group) {
                GroupFilter.All -> true
                GroupFilter.Ungrouped -> it.groupId == null
                is GroupFilter.Group -> it.groupId == group.id
            }
            grouped && (tag == null || tag in it.tags)
        }
        val needle = query.trim().lowercase()
        if (needle.isEmpty()) return inGroup.sortedWith(byUse(now))
        return inGroup
            .mapNotNull { entry -> score(entry, needle, label)?.let { entry to it } }
            .sortedWith(compareBy<Pair<Entry, Int>> { -it.second }.thenBy(byUse(now)) { it.first })
            .map { it.first }
    }

    fun score(entry: Entry, needle: String, label: (Tag) -> String? = { null }): Int? {
        val title = entry.title.lowercase()
        val username = entry.username?.lowercase().orEmpty()
        val hosts = entry.urls.map { host(it) }
        return when {
            title == needle -> 100
            title.startsWith(needle) -> 80
            title.split(' ', '-', '.', '_').any { it.startsWith(needle) } -> 70
            hosts.any { it.startsWith(needle) || it.contains(".$needle") } -> 60
            title.contains(needle) -> 50
            username.startsWith(needle) -> 40
            username.contains(needle) || hosts.any { it.contains(needle) } -> 30
            entry.groupName?.lowercase()?.contains(needle) == true -> 10
            entry.tags.any { Tags.matches(it, needle, label(it)) } -> 5
            else -> null
        }
    }

    fun app(url: String): String? =
        url.trim().takeIf { it.startsWith(APP_SCHEME, ignoreCase = true) }?.substring(APP_SCHEME.length)?.trim()?.takeIf { it.isNotEmpty() }

    fun site(url: String?): String? {
        if (url == null || url.trim().lowercase().startsWith("androidapp://")) return null
        return host(url).takeIf { it.isNotEmpty() && '.' in it }
    }

    fun host(url: String): String {
        val withoutScheme = url.trim().lowercase().substringAfter("://")
        return withoutScheme.substringBefore('/').substringBefore('?').substringBefore(':').removePrefix("www.")
    }
}
