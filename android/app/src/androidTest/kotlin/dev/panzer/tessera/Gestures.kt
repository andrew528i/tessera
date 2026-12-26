package dev.panzer.tessera

import android.graphics.Point
import android.graphics.Rect
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2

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

fun holdAndTouchElsewhere(from: Point, elsewhere: Point, whileHeld: () -> Unit, afterTouch: () -> Unit) {
    val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
    val pressed = SystemClock.uptimeMillis()
    fun touch(action: Int, points: List<Point>) {
        val properties = points.indices.map { index -> MotionEvent.PointerProperties().apply { id = index; toolType = MotionEvent.TOOL_TYPE_FINGER } }.toTypedArray()
        val coords = points.map { point -> MotionEvent.PointerCoords().apply { x = point.x.toFloat(); y = point.y.toFloat(); pressure = 1f; size = 1f } }.toTypedArray()
        val event = MotionEvent.obtain(pressed, SystemClock.uptimeMillis(), action, points.size, properties, coords, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
        automation.injectInputEvent(event, true)
        event.recycle()
    }
    val second = MotionEvent.ACTION_POINTER_INDEX_SHIFT.let { shift -> 1 shl shift }
    touch(MotionEvent.ACTION_DOWN, listOf(from))
    whileHeld()
    touch(MotionEvent.ACTION_POINTER_DOWN or second, listOf(from, elsewhere))
    afterTouch()
    touch(MotionEvent.ACTION_POINTER_UP or second, listOf(from, elsewhere))
    touch(MotionEvent.ACTION_UP, listOf(from))
}

fun settled(device: UiDevice, selector: BySelector, millis: Long = 15_000): UiObject2? {
    val deadline = SystemClock.uptimeMillis() + millis
    var last: Rect? = null
    while (SystemClock.uptimeMillis() < deadline) {
        val node = device.findObject(selector)
        val bounds = runCatching { node?.visibleBounds }.getOrNull()?.takeIf { it.width() > 0 && it.height() > 0 }
        if (node != null && bounds != null && bounds == last) return node
        last = bounds
        Thread.sleep(100)
    }
    return null
}
