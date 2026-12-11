package dev.panzer.tessera

import dev.panzer.tessera.data.Websites
import org.junit.Assert.assertEquals
import org.junit.Test

class WebsitesTest {
    @Test
    fun bareDomainsGetHttpsAndExplicitSchemesStay() {
        val typed = " github.com \n\nhttp://router.local\nGITHUB.COM\nhttps://mail.example.com/login\nandroidapp://com.example\nhttps://\n   \nmy bank"
        assertEquals(
            "https://github.com\nhttp://router.local\nhttps://mail.example.com/login\nandroidapp://com.example\nmy bank",
            Websites.normalize(typed),
        )
        assertEquals("", Websites.normalize(null))
        assertEquals(listOf("a.com", ""), Websites.lines("a.com\n"))
    }
}
