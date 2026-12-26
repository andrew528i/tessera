package dev.panzer.tessera.ui

import androidx.compose.runtime.mutableStateOf
import dev.panzer.tessera.ui.components.ALL_GROUPS

class ListFilters {
    val query = mutableStateOf("")
    val group = mutableStateOf(ALL_GROUPS)
    val tag = mutableStateOf<String?>(null)
    private var hiddenAt = 0L
    private var space: String? = null

    fun opened(space: String) {
        if (this.space != null && this.space != space) clear()
        this.space = space
    }

    fun hidden(now: Long) {
        hiddenAt = now
    }

    fun shown(now: Long, after: Long) {
        if (hiddenAt > 0 && now - hiddenAt >= after) clear()
        hiddenAt = 0
    }

    private fun clear() {
        query.value = ""
        group.value = ALL_GROUPS
        tag.value = null
    }
}
