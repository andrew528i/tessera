package dev.panzer.tessera

import dev.panzer.tessera.data.Websites
import org.junit.Assert.assertEquals
import org.junit.Test

class WebsitesTest {
    @Test
    fun linesKeepTheLastEmptyLineForTheEditor() {
        assertEquals(listOf("a.com", ""), Websites.lines("a.com\n"))
    }
}
