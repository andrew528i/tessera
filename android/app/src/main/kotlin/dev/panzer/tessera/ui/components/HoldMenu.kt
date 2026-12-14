package dev.panzer.tessera.ui.components

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.window.PopupProperties
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.launch

class HoldChoice(val label: String, val shown: String, val monospace: Boolean, val tag: String)

@Composable
fun HoldMenu(
    actionLabel: String,
    choices: suspend () -> List<HoldChoice>,
    onChoose: (Int) -> Unit,
    content: @Composable (Modifier) -> Unit,
) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    var shown by remember { mutableStateOf<List<HoldChoice>?>(null) }
    var hovered by remember { mutableStateOf<Int?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    val bounds = remember { mutableStateMapOf<Int, Rect>() }
    fun open() {
        hovered = null
        bounds.clear()
        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        scope.launch { shown = choices().takeIf { it.isNotEmpty() } }
    }
    fun choose(index: Int) {
        shown = null
        onChoose(index)
    }
    Box {
        content(
            Modifier
                .onGloballyPositioned { origin = it.positionOnScreen() }
                .semantics { onLongClick(actionLabel) { open(); true } }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
                        open()
                        do {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            event.changes.firstOrNull { it.id == down.id }?.let { change ->
                                val point = origin + change.position
                                hovered = bounds.entries.firstOrNull { it.value.contains(point) }?.key
                            }
                            event.changes.forEach { it.consume() }
                        } while (event.changes.any { it.pressed })
                        val chosen = hovered
                        hovered = null
                        if (chosen != null && shown != null) choose(chosen)
                    }
                },
        )
        DropdownMenu(
            expanded = shown != null,
            onDismissRequest = { shown = null },
            offset = DpOffset(20.dp, 0.dp),
            properties = PopupProperties(focusable = false),
            containerColor = Palette.raised,
        ) {
            shown?.forEachIndexed { index, choice ->
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(choice.label, style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                            Text(choice.shown, style = MaterialTheme.typography.titleMedium, color = Palette.text, fontFamily = if (choice.monospace) Mono else null)
                        }
                    },
                    onClick = { choose(index) },
                    modifier = Modifier
                        .background(if (hovered == index) Palette.accent.copy(alpha = 0.18f) else Palette.raised)
                        .onGloballyPositioned { bounds[index] = Rect(it.positionOnScreen(), it.size.toSize()) }
                        .testTag(choice.tag),
                )
            }
        }
    }
}
