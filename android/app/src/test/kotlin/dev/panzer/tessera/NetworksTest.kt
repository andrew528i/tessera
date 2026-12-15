package dev.panzer.tessera

import dev.panzer.tessera.data.Networks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Kind
import uniffi.tessera.Tag

class NetworksTest {
    private fun entry(title: String, username: String? = null, wifi: Boolean = true) = Entry(
        id = title,
        kind = Kind.LOGIN,
        title = title,
        username = username,
        urls = listOf("androidapp://com.android.settings"),
        groupId = null,
        groupName = null,
        hasPassword = true,
        hasTotp = false,
        totpPeriod = null,
        attachments = 0u,
        modified = 0u,
        trashed = null,
        used = null,
        tags = if (wifi) listOf(Tag.WIFI) else emptyList(),
    )

    @Test
    fun theNetworkNameComesFromItsFieldAndOnlyThenFromAnOldTitle() {
        assertEquals("Wi-Fi .", Networks.title("."))
        assertEquals(Networks.UNNAMED, Networks.title(""))
        assertEquals(".", Networks.named(entry("Country house", ".")))
        assertEquals("Cottage", Networks.named(entry("Wi-Fi Cottage")))
        assertNull(Networks.named(entry(Networks.UNNAMED)))
        assertNull(Networks.named(entry("Wi-Fi network 2")))
        assertNull(Networks.named(entry("Settings")))
    }

    @Test
    fun networksWithoutANameGetTheirOwnNumberedTitle() {
        assertEquals(Networks.UNNAMED, Networks.unnamedTitle(listOf("Settings")))
        assertEquals("Wi-Fi network 2", Networks.unnamedTitle(listOf("wi-fi network")))
        assertEquals("Wi-Fi network 3", Networks.unnamedTitle(listOf(Networks.UNNAMED, "Wi-Fi network 2")))
        assertTrue(Networks.isUnnamed("Wi-Fi network 3"))
        assertFalse(Networks.isUnnamed("Wi-Fi network lab"))
    }

    @Test
    fun onlyWifiEntriesMatchANetwork() {
        assertTrue(Networks.matches(entry("Country house", "."), "."))
        assertFalse("SSIDs are case sensitive", Networks.matches(entry("Wi-Fi Home"), "home"))
        assertFalse(Networks.matches(entry("Wi-Fi Home", wifi = false), "Home"))
        assertFalse(Networks.matches(entry(Networks.UNNAMED), ""))
    }

    @Test
    fun entriesNamedOnlyInTheTitleAreFoundForTheOneTimeMove() {
        val entries = listOf(entry("Wi-Fi Cottage"), entry("Wi-Fi Home", "Home"), entry(Networks.UNNAMED), entry("Wi-Fi Work", wifi = false))
        assertEquals(listOf("Wi-Fi Cottage" to "Cottage"), Networks.unnamed(entries).map { (entry, network) -> entry.title to network })
    }
}
