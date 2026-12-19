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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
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
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.panzer.tessera.ui.Touches
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlin.math.ceil
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class HoldChoice(val label: String, val shown: String, val monospace: Boolean, val tag: String, val expiresAt: Long? = null, val period: Long = 30, val icon: ImageVector? = null, val color: Color? = null)

@Composable
fun HoldMenu(
    actionLabel: String,
    choices: suspend () -> List<HoldChoice>,
    onChoose: (Int) -> Unit,
    onOpenChange: (Boolean) -> Unit = {},
    content: @Composable (Modifier) -> Unit,
) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    var shown by remember { mutableStateOf<List<HoldChoice>?>(null) }
    var hovered by remember { mutableStateOf<Int?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    var press by remember { mutableStateOf(IntOffset.Zero) }
    val tops = remember { mutableStateMapOf<Int, Float>() }
    var menu by remember { mutableStateOf(Rect.Zero) }
    var opening by remember { mutableStateOf<Job?>(null) }
    fun open(at: IntOffset) {
        press = at
        hovered = null
        tops.clear()
        menu = Rect.Zero
        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        opening?.cancel()
        opening = scope.launch(Dispatchers.Main.immediate) {
            shown = choices().takeIf { it.isNotEmpty() }
            onOpenChange(shown != null)
        }
    }
    fun close() {
        opening?.cancel()
        opening = null
        if (shown != null) onOpenChange(false)
        shown = null
        hovered = null
    }
    fun choose(index: Int) {
        close()
        onChoose(index)
    }
    fun under(point: Offset): Int? =
        if (shown == null || !menu.contains(point)) null else tops.entries.filter { it.value <= point.y }.maxByOrNull { it.value }?.key ?: tops.minByOrNull { it.value }?.key
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_PAUSE) close() }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    val token = remember { Any() }
    DisposableEffect(shown != null) {
        if (shown != null) Touches.holding(token, ::close)
        onDispose { Touches.released(token) }
    }
    val focused = LocalWindowInfo.current.isWindowFocused
    LaunchedEffect(focused) { if (!focused) close() }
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
                        var interrupted = false
                        do {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            if (event.changes.any { it.id != down.id && it.changedToDown() }) {
                                interrupted = true
                                close()
                            }
                            event.changes.firstOrNull { it.id == down.id }?.let { change -> if (!interrupted) hovered = under(origin + change.position) }
                            event.changes.forEach { it.consume() }
                        } while (event.changes.any { it.pressed })
                        val chosen = hovered
                        if (!interrupted && chosen != null && shown != null) choose(chosen) else close()
                    }
                },
        )
        shown?.let { list ->
            val (gap, margin) = with(LocalDensity.current) { GAP.roundToPx() to MARGIN.roundToPx() }
            Popup(
                popupPositionProvider = BesideFinger(press, gap, margin),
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
                        .onGloballyPositioned { menu = Rect(it.positionOnScreen(), it.size.toSize()) }
                        .testTag("holdMenu"),
                ) {
                    list.forEachIndexed { index, choice ->
                        if (index > 0) HorizontalDivider(color = Palette.muted.copy(alpha = 0.25f))
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = ROW_HEIGHT)
                                .background(if (hovered == index) Palette.accent.copy(alpha = 0.42f) else Palette.raised)
                                .clickable { choose(index) }
                                .onGloballyPositioned { tops[index] = it.positionOnScreen().y }
                                .padding(horizontal = 16.dp, vertical = 10.dp)
                                .testTag(choice.tag),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            choice.icon?.let { icon ->
                                Icon(icon, contentDescription = null, tint = choice.color ?: Palette.accent, modifier = Modifier.size(22.dp))
                                Spacer(Modifier.width(14.dp))
                            }
                            Column(Modifier.weight(1f)) {
                                if (choice.label.isNotEmpty()) Text(choice.label, style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                                Text(choice.shown, style = MaterialTheme.typography.titleMedium, color = choice.color ?: Palette.text, fontFamily = if (choice.monospace) Mono else null, maxLines = 1)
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

private class BesideFinger(private val press: IntOffset, private val gap: Int, private val margin: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val finger = anchorBounds.topLeft + press
        val (width, height) = popupContentSize
        fun clampX(x: Int) = x.coerceIn(margin, (windowSize.width - width - margin).coerceAtLeast(margin))
        fun clampY(y: Int) = y.coerceIn(margin, (windowSize.height - height - margin).coerceAtLeast(margin))
        val left = finger.x - gap - width
        val above = finger.y - gap - height
        return when {
            left >= margin -> IntOffset(left, clampY(finger.y - height / 2))
            above >= margin -> IntOffset(clampX(finger.x - width / 2), above)
            else -> IntOffset(clampX(finger.x - width / 2), clampY(finger.y + gap))
        }
    }
}

private val SHAPE = RoundedCornerShape(14.dp)
private val ROW_HEIGHT = 64.dp
private val GAP = 20.dp
private val MARGIN = 12.dp
private const val TICK_MILLIS = 1000L
