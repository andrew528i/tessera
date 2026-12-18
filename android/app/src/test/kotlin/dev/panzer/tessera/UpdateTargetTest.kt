package dev.panzer.tessera

import dev.panzer.tessera.data.PLAY_STORE_URL
import dev.panzer.tessera.data.RELEASES_URL
import dev.panzer.tessera.data.newerFormatUpdateUrl
import org.junit.Assert.assertEquals
import org.junit.Test

class UpdateTargetTest {
    @Test
    fun newerFormatUpdateGoesToPlayForThePlayFlavorAndReleasesForFull() {
        assertEquals(PLAY_STORE_URL, newerFormatUpdateUrl(true))
        assertEquals("https://play.google.com/store/apps/details?id=dev.panzer.tessera", newerFormatUpdateUrl(true))
        assertEquals(RELEASES_URL, newerFormatUpdateUrl(false))
        assertEquals("https://github.com/andrew528i/tessera/releases", newerFormatUpdateUrl(false))
    }
}
