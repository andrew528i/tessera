package dev.panzer.tessera.ui

import androidx.compose.runtime.mutableStateOf
import dev.panzer.tessera.ui.components.ALL_GROUPS

class ListFilters {
    val query = mutableStateOf("")
    val group = mutableStateOf(ALL_GROUPS)
    val tag = mutableStateOf<String?>(null)
    private var hiddenAt = 0L

    fun hidden(now: Long) {
        hiddenAt = now
    }

    fun shown(now: Long, after: Long) {
        if (hiddenAt > 0 && now - hiddenAt >= after) {
            query.value = ""
            group.value = ALL_GROUPS
            tag.value = null
        }
        hiddenAt = 0
    }
}
