package dev.panzer.tessera

import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.visible
import java.net.InetAddress
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind
import uniffi.tessera.Tag

class SearchTest {
    private fun entry(id: String, title: String, username: String? = null, url: String? = null, group: String? = null, tags: List<Tag> = emptyList(), kind: Kind = Kind.LOGIN, notes: String? = null) = Entry(
        id = id,
        kind = kind,
        title = title,
        username = username,
        urls = listOfNotNull(url),
        groupId = group,
        groupName = group,
        hasPassword = true,
        hasTotp = false,
        totpPeriod = null,
        attachments = 0u,
        modified = 0u,
        trashed = null,
        used = null,
        tags = tags,
        notes = notes,
    )

    private val entries = listOf(
        entry("1", "GitHub", "octocat", "https://github.com", "Work"),
        entry("2", "Gmail", "me@gmail.com", "https://mail.google.com"),
        entry("3", "Proton Mail", "me@proton.me", "https://account.proton.me"),
        entry("4", "Bank", "me", "https://online.bank.example", "Money"),
    )

    @Test
    fun groupAndTagFiltersNarrowTheListBeforeTheCoreRanksIt() {
        val tagged = entries + listOf(
            entry("5", "Wi-Fi HomeNet", url = "androidapp://com.android.settings", tags = listOf(Tag.WIFI)),
            entry("6", "Office", group = "Work", tags = listOf(Tag.WIFI, Tag.TOTP)),
        )
        assertEquals(listOf("GitHub", "Office"), Search.narrow(tagged, GroupFilter.Group("Work")).map { it.title })
        assertEquals(listOf("Gmail", "Proton Mail", "Wi-Fi HomeNet"), Search.narrow(tagged, GroupFilter.Ungrouped).map { it.title })
        assertEquals(listOf("Wi-Fi HomeNet", "Office"), Search.narrow(tagged, GroupFilter.All, Tag.WIFI).map { it.title })
        assertEquals(listOf("Office"), Search.narrow(tagged, GroupFilter.Group("Work"), Tag.WIFI).map { it.title })
        assertEquals(Tag.entries.size, Tag.entries.map(Tags::name).toSet().size)
    }

    @Test
    fun wordsInANoteBodyFindTheNote() {
        val note = entry("9", "Trip", kind = Kind.NOTE, notes = "# Rome\nBook the Colosseum tour")
        val found = Search.filter(entries + note, "colosseum", GroupFilter.All)
        assertEquals(listOf("Trip"), found.map { it.title })
        val both = Search.filter(entries + note, "rome colosseum", GroupFilter.All)
        assertEquals(listOf("Trip"), both.map { it.title })
    }

    @Test
    fun hostsDropSchemesPortsPathsAndWww() {
        assertEquals("example.com", Search.host("HTTPS://www.Example.com:8443/login?next=1"))
        assertEquals("example.com", Search.host("example.com/path"))
    }

    @Test
    fun websiteIconsComeOnlyFromWebAddresses() {
        assertEquals("github.com", Search.site("https://www.github.com/login"))
        assertNull(Search.site("androidapp://com.example.app"))
        assertNull(Search.site("localhost"))
        assertNull(Search.site(null))
    }

    @Test
    fun peerAddressesSplitIntoHostAndPort() {
        assertEquals("panzer.local" to 7700, Addresses.split("panzer.local:7700"))
        assertEquals("fe80::1" to 7700, Addresses.split("[fe80::1]:7700"))
        assertEquals("10.0.2.2" to 17710, Addresses.split(" 10.0.2.2:17710 "))
        assertNull(Addresses.split("panzer.local"))
        assertNull(Addresses.split("panzer.local:0"))
        assertNull(Addresses.split(":7700"))
        assertTrue(listOf("192.168.1.20", "10.0.2.2", "172.20.0.1", "169.254.1.1", "127.0.0.1", "fe80::1", "fd12::1").all { Addresses.isLocal(InetAddress.getByName(it)) })
        assertFalse(listOf("203.0.113.7", "8.8.8.8", "2001:db8::1", "200:1234::1").any { Addresses.isLocal(InetAddress.getByName(it)) })
    }

    @Test
    fun awayFromALocalNetworkHomeAddressesAreNotEvenTried() = runTest {
        assertEquals("192.168.1.20:7700", Addresses.resolve("192.168.1.20:7700"))
        assertNull(Addresses.resolve("192.168.1.20:7700", local = false))
        assertNull(Addresses.resolve("[fe80::1]:7700", local = false))
        assertNull(Addresses.resolve("panzer.local:7700", local = false))
        assertEquals("100.64.0.7:7700", Addresses.resolve("100.64.0.7:7700", local = false))
        assertNotNull(Addresses.resolve("[200:1234::1]:7700", local = false))
    }

    @Test
    fun hiddenFeaturesLeaveNoTraceInTheListTagsOrGroupCounts() {
        val vault = entries + listOf(
            entry("5", "Server", group = "Work", tags = listOf(Tag.SSH), kind = Kind.SSH),
            entry("6", "Scans", group = "Work", tags = listOf(Tag.NOTE, Tag.FILES), kind = Kind.NOTE),
        )
        val shown = visible(vault)
        assertEquals(Features.SSH_KEYS, shown.any { it.title == "Server" })
        assertEquals(listOfNotNull(Tag.NOTE, Tag.FILES.takeIf { Features.FILES }), shown.single { it.title == "Scans" }.tags)
        val counted = visible(listOf(GroupInfo("Work", "Work", 3u)), vault).single().count
        assertEquals("the group counts what is listed", shown.count { it.groupId == "Work" }.toUInt(), counted)
    }

    @Test
    fun appLinksAreToldApartFromWebsites() {
        assertEquals("com.discord", Search.app("androidapp://com.discord"))
        assertEquals("com.android.settings", Search.app(" ANDROIDAPP://com.android.settings "))
        assertNull(Search.app("https://discord.com"))
        assertNull(Search.app("androidapp://"))
        assertNull(Search.app("discord.com"))
    }
}
