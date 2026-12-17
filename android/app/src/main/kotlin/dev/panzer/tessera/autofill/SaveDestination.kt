package dev.panzer.tessera.autofill

import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind

sealed interface SaveDestination {
    data class Update(val id: String, val title: String, val groupId: String?) : SaveDestination
    data class New(val groupId: String?) : SaveDestination
}

object SaveDestinations {
    private fun related(entries: List<Entry>, target: Target): List<Entry> =
        Matcher.hinted(entries.filter { it.kind == Kind.LOGIN && it.trashed == null }, target).filter { Matcher.belongs(it, target) }

    fun lockedMatch(entries: List<Entry>, target: Target, login: String): Entry? {
        val name = login.trim()
        if (name.isEmpty()) return null
        return related(entries, target).firstOrNull { it.username?.equals(name, ignoreCase = true) == true }
    }

    fun defaultGroup(entries: List<Entry>, groups: List<GroupInfo>, target: Target, lastGroup: String?): String? {
        val known = groups.map { it.id }.toSet()
        related(entries, target).firstNotNullOfOrNull { entry -> entry.groupId?.takeIf { it in known } }?.let { return it }
        return lastGroup?.takeIf { it in known }
    }

    fun choose(
        match: MatchResult?,
        entries: List<Entry>,
        groups: List<GroupInfo>,
        target: Target,
        lastGroup: String?,
        locked: Boolean,
        login: String,
    ): SaveDestination {
        if (locked) {
            val found = lockedMatch(entries, target, login)
            return if (found != null) SaveDestination.Update(found.id, found.title, found.groupId) else SaveDestination.New(defaultGroup(entries, groups, target, lastGroup))
        }
        val id = match?.id
        val title = match?.title
        val found = id?.let { key -> entries.firstOrNull { it.id == key } }
        if (id != null && title != null && found != null) return SaveDestination.Update(id, title, found.groupId)
        return SaveDestination.New(defaultGroup(entries, groups, target, lastGroup))
    }

    fun valid(destination: SaveDestination, entries: List<Entry>, groups: List<GroupInfo>): Boolean = when (destination) {
        is SaveDestination.Update -> entries.any { it.id == destination.id }
        is SaveDestination.New -> destination.groupId == null || groups.any { it.id == destination.groupId }
    }
}
