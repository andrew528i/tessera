package dev.panzer.tessera

import androidx.compose.ui.graphics.Color
import dev.panzer.tessera.data.passwordLength
import dev.panzer.tessera.ui.components.outlinedTint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PasswordsTest {
    @Test
    fun passwordLengthCountsCodePointsLikeTheCore() {
        assertEquals(8, "abcdefgh".passwordLength())
        assertEquals(4, "🔐🔐🔐🔐".passwordLength())
        assertEquals(8, "ab🔐cdefg".passwordLength())
        assertTrue("four emoji are eight UTF-16 units", "🔐🔐🔐🔐".length == 8)
    }

    @Test
    fun aDisabledOutlinedButtonUsesAFadedTint() {
        val normal = Color(0xFFD93A3A)
        val disabled = Color(0xFF6F7580)
        assertEquals(normal, outlinedTint(true, normal, disabled))
        val off = outlinedTint(false, normal, disabled)
        assertNotEquals(normal, off)
        assertTrue(off.alpha < 1f)
    }
}
