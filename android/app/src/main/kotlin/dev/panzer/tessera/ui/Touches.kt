package dev.panzer.tessera.ui

import android.view.MotionEvent
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import dev.panzer.tessera.TesseraApplication

object Touches {
    private var holder: Any? = null
    private var dismiss: (() -> Unit)? = null
    private var cancelled = false

    fun holding(token: Any, close: () -> Unit) {
        holder = token
        dismiss = close
    }

    fun released(token: Any) {
        if (holder === token) {
            holder = null
            dismiss = null
        }
    }

    fun dispatch(event: MotionEvent, pass: (MotionEvent) -> Boolean): Boolean {
        if (cancelled) {
            if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) cancelled = false
            return true
        }
        val close = dismiss
        if (close == null || event.actionMasked != MotionEvent.ACTION_POINTER_DOWN) return pass(event)
        close()
        cancelled = true
        val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
        val _ = pass(cancel)
        cancel.recycle()
        return true
    }
}

fun Modifier.keepsAwake(app: TesseraApplication) = pointerInput(app) {
    awaitPointerEventScope {
        while (true) {
            awaitPointerEvent(PointerEventPass.Initial)
            app.touched()
        }
    }
}
