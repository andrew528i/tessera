package dev.panzer.tessera

import dev.panzer.tessera.data.themeOf
import dev.panzer.tessera.ui.theme.ThemeMode
import dev.panzer.tessera.data.LOCK_CHOICES
import dev.panzer.tessera.data.key
import uniffi.tessera.LockAfter
import dev.panzer.tessera.data.lockAfterOf
import org.junit.Assert.assertEquals
import org.junit.Test

class SettingsTest {
    @Test
    fun theThemeDefaultsToSystemAndUnknownValuesFallBack() {
        assertEquals(ThemeMode.SYSTEM, themeOf(null))
        assertEquals(ThemeMode.SYSTEM, themeOf("neon"))
        assertEquals(ThemeMode.LIGHT, themeOf("light"))
        assertEquals(ThemeMode.DARK, themeOf("dark"))
        assertEquals(listOf("system", "light", "dark"), ThemeMode.CHOICES.map { it.key })
    }

    @Test
    fun theLockChoicesAreInTheOrderTheUserSeesThem() {
        assertEquals(
            listOf("leave", "1", "3", "5", "15", "60", "screen_off", "restart"),
            LOCK_CHOICES.map { it.key },
        )
    }

    @Test
    fun anOldMinuteValueKeepsItsTimeout() {
        assertEquals(LockAfter.THREE_MINUTES, lockAfterOf(null, 3))
        assertEquals(LockAfter.ONE_MINUTE, lockAfterOf(null, 1))
        assertEquals(LockAfter.FIVE_MINUTES, lockAfterOf(null, 5))
        assertEquals(LockAfter.FIFTEEN_MINUTES, lockAfterOf(null, 15))
        assertEquals("an unknown old value falls back to the default", LockAfter.THREE_MINUTES, lockAfterOf(null, 7))
    }

    @Test
    fun theStoredChoiceWinsAndUnknownValuesFallBack() {
        assertEquals(LockAfter.SCREEN_OFF, lockAfterOf("screen_off", 15))
        assertEquals(LockAfter.ONE_HOUR, lockAfterOf("60", null))
        assertEquals(LockAfter.THREE_MINUTES, lockAfterOf("nonsense", null))
        assertEquals(LockAfter.THREE_MINUTES, lockAfterOf(null, null))
    }
}
