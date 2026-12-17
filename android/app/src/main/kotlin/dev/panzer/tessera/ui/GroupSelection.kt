package dev.panzer.tessera.ui

import androidx.compose.runtime.mutableStateMapOf
import uniffi.tessera.Entry

class GroupSelection(private val group: String) {
    private val toggled = mutableStateMapOf<String, Boolean>()

    fun checked(entry: Entry): Boolean = toggled[entry.id] ?: (entry.groupId == group)

    fun toggle(entry: Entry) {
        toggled[entry.id] = !checked(entry)
    }

    fun moves(entries: List<Entry>): Map<String, String?> =
        entries.filter { checked(it) != (it.groupId == group) }.associate { it.id to if (checked(it)) group else null }
}

fun splitByGroup(entries: List<Entry>, group: String): Pair<List<Entry>, List<Entry>> {
    val inside = entries.filter { it.groupId == group }
    val rest = entries.filter { it.groupId != group }
    return inside to (rest.filter { it.groupId == null } + rest.filter { it.groupId != null })
}
