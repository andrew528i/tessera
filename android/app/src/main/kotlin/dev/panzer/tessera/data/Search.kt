package dev.panzer.tessera.data

import uniffi.tessera.Entry
import uniffi.tessera.Tag
import uniffi.tessera.TagLabel
import uniffi.tessera.searchEntries

sealed interface GroupFilter {
    data object All : GroupFilter
    data object Ungrouped : GroupFilter
    data class Group(val id: String) : GroupFilter
}

object Search {
    private const val APP_SCHEME = "androidapp://"

    fun filter(
        entries: List<Entry>,
        query: String,
        group: GroupFilter,
        tag: Tag? = null,
        now: Long = System.currentTimeMillis(),
        label: (Tag) -> String? = { null },
    ): List<Entry> {
        val labels = Tag.entries.mapNotNull { known -> label(known)?.let { TagLabel(known, it) } }
        return searchEntries(narrow(entries, group, tag), query, labels, now.toULong())
    }

    fun narrow(entries: List<Entry>, group: GroupFilter, tag: Tag? = null): List<Entry> = entries.filter {
        val grouped = when (group) {
            GroupFilter.All -> true
            GroupFilter.Ungrouped -> it.groupId == null
            is GroupFilter.Group -> it.groupId == group.id
        }
        grouped && (tag == null || tag in it.tags)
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
