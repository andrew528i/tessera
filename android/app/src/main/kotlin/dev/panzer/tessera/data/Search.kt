package dev.panzer.tessera.data

import uniffi.tessera.Entry

sealed interface GroupFilter {
    data object All : GroupFilter
    data object Ungrouped : GroupFilter
    data class Group(val id: String) : GroupFilter
}

object Search {
    val byUse: Comparator<Entry> = compareByDescending<Entry> { it.used ?: 0uL }.thenBy { it.title.lowercase() }

    fun filter(entries: List<Entry>, query: String, group: GroupFilter): List<Entry> {
        val inGroup = entries.filter {
            when (group) {
                GroupFilter.All -> true
                GroupFilter.Ungrouped -> it.groupId == null
                is GroupFilter.Group -> it.groupId == group.id
            }
        }
        val needle = query.trim().lowercase()
        if (needle.isEmpty()) return inGroup.sortedWith(byUse)
        return inGroup
            .mapNotNull { entry -> score(entry, needle)?.let { entry to it } }
            .sortedWith(compareBy<Pair<Entry, Int>> { -it.second }.thenBy(byUse) { it.first })
            .map { it.first }
    }

    fun score(entry: Entry, needle: String): Int? {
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
            else -> null
        }
    }

    fun site(url: String?): String? {
        if (url == null || url.trim().lowercase().startsWith("androidapp://")) return null
        return host(url).takeIf { it.isNotEmpty() && '.' in it }
    }

    fun host(url: String): String {
        val withoutScheme = url.trim().lowercase().substringAfter("://")
        return withoutScheme.substringBefore('/').substringBefore('?').substringBefore(':').removePrefix("www.")
    }
}
