package dev.panzer.tessera.ui

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * Opens an entry from the edit screen's duplicate dialog: preloads it off the main thread and
 * then replaces the edit screen with the item screen. A second tap while the first is still
 * loading is ignored, and the posted navigation only runs when the app is still on the screen
 * that asked for it (the user may have pressed Back in the meantime).
 */
internal class FreshOpen(
    private val scope: CoroutineScope,
    private val post: (() -> Unit) -> Unit,
    private val currentRoute: () -> String?,
    private val active: () -> Boolean = { true },
    private val preload: suspend (String) -> Unit,
    private val navigate: (String) -> Unit,
) {
    private var busy = false

    fun start(id: String) {
        if (busy) return
        busy = true
        val from = currentRoute()
        scope.launch {
            preload(id)
            post {
                if (active() && currentRoute() == from) navigate(id)
                busy = false
            }
        }
    }
}
