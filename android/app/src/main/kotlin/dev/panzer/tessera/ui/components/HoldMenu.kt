package dev.panzer.tessera.ui.components

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlin.math.ceil
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class HoldChoice(val label: String, val shown: String, val monospace: Boolean, val tag: String, val expiresAt: Long? = null, val period: Long = 30)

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
    var size by remember { mutableStateOf(IntSize.Zero) }
    var press by remember { mutableStateOf(IntOffset.Zero) }
    val bounds = remember { mutableStateMapOf<Int, Rect>() }
    fun open(at: IntOffset) {
        press = at
        hovered = null
        bounds.clear()
        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        scope.launch { shown = choices().takeIf { it.isNotEmpty() } }
    }
    fun close() {
        shown = null
        hovered = null
    }
    fun choose(index: Int) {
        close()
        onChoose(index)
    }
    LaunchedEffect(shown) {
        val expiring = shown?.mapNotNull { it.expiresAt }?.minOrNull() ?: return@LaunchedEffect
        delay((expiring - System.currentTimeMillis()).coerceAtLeast(0))
        if (shown != null) shown = choices().takeIf { it.isNotEmpty() }
    }
    Box {
        content(
            Modifier
                .onGloballyPositioned {
                    origin = it.positionOnScreen()
                    size = it.size
                }
                .semantics { onLongClick(actionLabel) { open(IntOffset(size.width / 2, size.height / 2)); true } }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
                        open(IntOffset(down.position.x.toInt(), down.position.y.toInt()))
                        do {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            event.changes.firstOrNull { it.id == down.id }?.let { change ->
                                val point = origin + change.position
                                hovered = bounds.entries.firstOrNull { it.value.contains(point) }?.key
                            }
                            event.changes.forEach { it.consume() }
                        } while (event.changes.any { it.pressed })
                        val chosen = hovered
                        if (chosen != null && shown != null) choose(chosen) else close()
                    }
                },
        )
        shown?.let { list ->
            val gap = with(LocalDensity.current) { GAP.roundToPx() }
            Popup(
                popupPositionProvider = UnderFinger(press, gap),
                onDismissRequest = ::close,
                properties = PopupProperties(focusable = false),
            ) {
                Column(
                    Modifier
                        .width(IntrinsicSize.Max)
                        .widthIn(min = 220.dp, max = 320.dp)
                        .shadow(12.dp, SHAPE)
                        .clip(SHAPE)
                        .background(Palette.raised)
                        .border(1.dp, Palette.muted.copy(alpha = 0.35f), SHAPE)
                        .testTag("holdMenu"),
                ) {
                    list.forEachIndexed { index, choice ->
                        if (index > 0) HorizontalDivider(color = Palette.muted.copy(alpha = 0.25f))
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .background(if (hovered == index) Palette.accent.copy(alpha = 0.22f) else Palette.raised)
                                .clickable { choose(index) }
                                .padding(horizontal = 16.dp, vertical = 10.dp)
                                .onGloballyPositioned { bounds[index] = Rect(it.positionOnScreen(), it.size.toSize()) }
                                .testTag(choice.tag),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(choice.label, style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                                Text(choice.shown, style = MaterialTheme.typography.titleMedium, color = Palette.text, fontFamily = if (choice.monospace) Mono else null, maxLines = 1)
                            }
                            choice.expiresAt?.let { expiresAt ->
                                Spacer(Modifier.width(12.dp))
                                SecondsLeft(expiresAt, choice.period)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun SecondsLeft(expiresAt: Long, period: Long) {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(expiresAt) {
        while (now < expiresAt) {
            delay(TICK_MILLIS - now % TICK_MILLIS)
            now = System.currentTimeMillis()
        }
    }
    val seconds = ceil((expiresAt - now).coerceAtLeast(0) / TICK_MILLIS.toDouble()).toLong()
    Countdown(seconds, period, Modifier.testTag("remaining"), size = 30.dp)
}

private class UnderFinger(private val press: IntOffset, private val gap: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val finger = anchorBounds.topLeft + press
        val x = (finger.x - popupContentSize.width / 2).coerceIn(gap, (windowSize.width - popupContentSize.width - gap).coerceAtLeast(gap))
        val below = finger.y + gap
        val y = if (below + popupContentSize.height <= windowSize.height - gap) below else (finger.y - gap - popupContentSize.height).coerceAtLeast(gap)
        return IntOffset(x, y)
    }
}

private val SHAPE = RoundedCornerShape(14.dp)
private val GAP = 44.dp
private const val TICK_MILLIS = 1000L
