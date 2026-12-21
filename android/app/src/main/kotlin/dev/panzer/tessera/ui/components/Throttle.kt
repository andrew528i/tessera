package dev.panzer.tessera.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import uniffi.tessera.TesseraException

class Throttle(initial: Int = 0) {
    var seconds by mutableStateOf(initial)
        private set

    val active: Boolean get() = seconds > 0

    fun adopt(failure: Throwable): Boolean {
        if (failure is TesseraException.Throttled) {
            seconds = failure.seconds.toInt()
            return true
        }
        return false
    }

    fun tick() {
        if (seconds > 0) seconds -= 1
    }
}

@Composable
fun rememberThrottle(): Throttle {
    val saver = Saver<Throttle, Int>(save = { it.seconds }, restore = { Throttle(it) })
    val throttle = rememberSaveable(saver = saver) { Throttle() }
    LaunchedEffect(throttle.seconds) {
        if (throttle.seconds > 0) {
            delay(1000)
            throttle.tick()
        }
    }
    return throttle
}
