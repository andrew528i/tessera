package dev.panzer.tessera

import dev.panzer.tessera.ui.components.Throttle
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.TesseraException

class ThrottleTest {
    private var now = 1_000_000L
    private val throttle = Throttle { now }

    @Test
    fun theCountdownIsTheTimeLeftNotTheNumberOfTicks() {
        assertTrue(throttle.adopt(TesseraException.Throttled(10u)))
        assertEquals(10, throttle.seconds)
        now += 7_400
        throttle.refresh()
        assertEquals("a long pause in the background still counts", 3, throttle.seconds)
        assertEquals(600, throttle.untilNextSecond())
        now += 2_600
        throttle.refresh()
        assertFalse(throttle.active)
        assertEquals(0, throttle.untilNextSecond())
    }

    @Test
    fun theWaitReportedByTheCoreReplacesTheOneShown() {
        throttle.start(5)
        throttle.start(0)
        assertFalse("the core says the wait is over, for example after a good password elsewhere", throttle.active)
        throttle.start(30)
        assertEquals(30, throttle.seconds)
    }

    @Test
    fun otherFailuresAreLeftToTheForm() {
        assertFalse(throttle.adopt(TesseraException.WrongPassword()))
        assertFalse(throttle.active)
    }
}
