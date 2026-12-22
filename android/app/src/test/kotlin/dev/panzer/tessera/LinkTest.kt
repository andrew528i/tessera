package dev.panzer.tessera

import dev.panzer.tessera.data.Link
import dev.panzer.tessera.data.linkOf
import org.junit.Assert.assertEquals
import org.junit.Test

class LinkTest {
    @Test
    fun networkCapabilitiesMapToTheBackgroundSyncRule() {
        assertEquals(Link.Unmetered, linkOf(roaming = false, metered = false))
        assertEquals(Link.Metered, linkOf(roaming = false, metered = true))
        assertEquals(Link.Roaming, linkOf(roaming = true, metered = true))
        assertEquals(Link.Roaming, linkOf(roaming = true, metered = false))
    }
}
