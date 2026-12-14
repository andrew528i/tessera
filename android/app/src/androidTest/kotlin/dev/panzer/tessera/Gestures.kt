package dev.panzer.tessera

import android.graphics.Point
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.test.platform.app.InstrumentationRegistry

private const val STEPS = 12

fun holdAndSlide(from: Point, to: () -> Point) {
    val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
    val pressed = SystemClock.uptimeMillis()
    fun touch(action: Int, point: Point) {
        val event = MotionEvent.obtain(pressed, SystemClock.uptimeMillis(), action, point.x.toFloat(), point.y.toFloat(), 0)
        event.source = InputDevice.SOURCE_TOUCHSCREEN
        automation.injectInputEvent(event, true)
        event.recycle()
    }
    touch(MotionEvent.ACTION_DOWN, from)
    val end = to()
    repeat(STEPS) { step ->
        touch(MotionEvent.ACTION_MOVE, Point(from.x + (end.x - from.x) * (step + 1) / STEPS, from.y + (end.y - from.y) * (step + 1) / STEPS))
        Thread.sleep(16)
    }
    touch(MotionEvent.ACTION_UP, end)
}
