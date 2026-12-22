package dev.panzer.tessera.ui.components

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import dev.panzer.tessera.TesseraApplication
import kotlinx.coroutines.delay
import uniffi.tessera.TesseraException

class Throttle(private val now: () -> Long) {
    private var until = 0L

    var seconds by mutableIntStateOf(0)
        private set

    val active: Boolean get() = seconds > 0

    fun adopt(failure: Throwable): Boolean {
        if (failure !is TesseraException.Throttled) return false
        start(failure.seconds.toInt())
        return true
    }

    fun start(wait: Int) {
        until = if (wait > 0) now() + wait * 1000L else 0L
        refresh()
    }

    fun refresh() {
        val left = until - now()
        seconds = if (left > 0) ((left + 999) / 1000).toInt() else 0
    }

    fun untilNextSecond(): Long {
        val left = until - now()
        return if (left > 0) (left - 1) % 1000 + 1 else 0
    }

    companion object {
        val shared = Throttle { SystemClock.elapsedRealtime() }
    }
}

@Composable
fun rememberThrottle(): Throttle {
    val app = TesseraApplication.of(LocalContext.current)
    val throttle = Throttle.shared
    LaunchedEffect(Unit) {
        runCatching { app.vault.throttleSeconds() }.onSuccess { throttle.start(it) }
    }
    LaunchedEffect(throttle.seconds) {
        if (throttle.active) {
            delay(throttle.untilNextSecond())
            throttle.refresh()
        }
    }
    return throttle
}
