package dev.panzer.tessera.ui.components

import android.view.inspector.WindowInspector
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine

private const val VEIL_DELAY = 120L
private const val VEIL_POLL = 150L
private const val VEIL_MILLIS = 160
private val VEIL_BLUR = 24.dp

@Stable
class Veil {
    var veiled by mutableStateOf(false)
        private set
    var sudden by mutableStateOf(false)
        private set
    private val focused = MutableStateFlow(true)

    fun focusChanged(hasFocus: Boolean) {
        focused.value = hasFocus
    }

    suspend fun follow(lifecycle: Lifecycle) {
        combine(focused, lifecycle.currentStateFlow) { focused, state -> focused to !state.isAtLeast(Lifecycle.State.RESUMED) }
            .collectLatest { (focused, away) ->
                sudden = away
                when {
                    away -> veiled = true
                    focused -> veiled = false
                    else -> {
                        delay(VEIL_DELAY)
                        while (true) {
                            veiled = WindowInspector.getGlobalWindowViews().none { it.hasWindowFocus() }
                            delay(VEIL_POLL)
                        }
                    }
                }
            }
    }
}

val LocalVeil = staticCompositionLocalOf<Veil> { error("No veil was provided") }

@Composable
fun Modifier.veiled(): Modifier {
    val veil = LocalVeil.current
    val radius by animateDpAsState(if (veil.veiled) VEIL_BLUR else 0.dp, if (veil.sudden) snap() else tween(VEIL_MILLIS), label = "veil")
    return if (radius > 0.dp) blur(radius, BlurredEdgeTreatment.Unbounded) else this
}

@Composable
fun Ungated(content: @Composable () -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    val stage by vault.stage.collectAsStateWithLifecycle()
    val session by vault.session.collectAsStateWithLifecycle()
    if (stage == Stage.Unlocked && session == null) content()
}
