package dev.panzer.tessera.ui.components

import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.offset
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.delay

@Composable
fun pressedScale(source: InteractionSource, pressed: Float = PRESSED_SCALE): Float {
    val down by source.collectIsPressedAsState()
    return animateFloatAsState(if (down) pressed else 1f, spring(stiffness = Spring.StiffnessMedium), label = "pressed").value
}

fun Modifier.scaled(scale: Float): Modifier = graphicsLayer {
    scaleX = scale
    scaleY = scale
}

class Shake {
    internal val offset = Animatable(0f)

    suspend fun play(view: View) {
        view.performHapticFeedback(HapticFeedbackConstants.REJECT)
        offset.snapTo(0f)
        offset.animateTo(
            0f,
            keyframes {
                durationMillis = SHAKE_MILLIS
                -SHAKE_DP at 50
                SHAKE_DP at 120
                -SHAKE_DP * 0.66f at 190
                SHAKE_DP * 0.66f at 260
                -SHAKE_DP * 0.33f at 330
            },
        )
    }
}

@Composable
fun rememberShake(): Shake = remember { Shake() }

fun Modifier.shaking(shake: Shake): Modifier = offset { IntOffset(shake.offset.value.dp.roundToPx(), 0) }

@Composable
fun CopyButton(description: String, onCopy: () -> Unit, modifier: Modifier = Modifier, tint: Color = Palette.accent, tag: String = "") {
    var copies by remember { mutableIntStateOf(0) }
    LaunchedEffect(copies) {
        if (copies > 0) {
            delay(COPIED_MILLIS)
            copies = 0
        }
    }
    IconButton(
        onClick = {
            onCopy()
            copies++
        },
        modifier = modifier.testTag(tag),
    ) {
        AnimatedContent(
            targetState = copies > 0,
            transitionSpec = { (fadeIn() + scaleIn(spring(dampingRatio = Spring.DampingRatioMediumBouncy), initialScale = 0.6f)) togetherWith fadeOut() },
            label = "copied",
        ) { done ->
            Icon(if (done) Icons.Rounded.Check else Icons.Rounded.ContentCopy, contentDescription = description, tint = tint)
        }
    }
}

private const val PRESSED_SCALE = 0.96f
private const val SHAKE_MILLIS = 400
private const val SHAKE_DP = 10f
private const val COPIED_MILLIS = 1600L
