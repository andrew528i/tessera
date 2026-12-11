package dev.panzer.tessera

import dev.panzer.tessera.ui.theme.Palette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteTest {
    @Test
    fun tilesStayWithATitleAndSpreadAcrossThePalette() {
        assertEquals(Palette.tile("GitHub"), Palette.tile("  github "))
        assertTrue(Palette.tile("GitHub") in Palette.tiles)
        val titles = listOf("GitHub", "GitLab", "Mail", "Bank", "Wi-Fi", "Proton", "Slack", "Steam", "Visa", "Router", "VPN", "Notes")
        assertTrue(titles.map(Palette::tile).toSet().size >= 6)
    }
}
