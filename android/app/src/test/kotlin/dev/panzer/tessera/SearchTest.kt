package dev.panzer.tessera

import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Hub
import dev.panzer.tessera.data.Search
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Kind

class SearchTest {
    private fun entry(id: String, title: String, username: String? = null, url: String? = null, group: String? = null) = Entry(
        id = id,
        kind = Kind.LOGIN,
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
    )

    private val entries = listOf(
        entry("1", "GitHub", "octocat", "https://github.com", "Work"),
        entry("2", "Gmail", "me@gmail.com", "https://mail.google.com"),
        entry("3", "Proton Mail", "me@proton.me", "https://account.proton.me"),
        entry("4", "Bank", "me", "https://online.bank.example", "Money"),
    )

    @Test
    fun emptyQueriesListEverythingAlphabetically() {
        assertEquals(listOf("Bank", "GitHub", "Gmail", "Proton Mail"), Search.filter(entries, " ", GroupFilter.All).map { it.title })
    }

    @Test
    fun titlePrefixesBeatWordsWhichBeatHostsAndUsernames() {
        assertEquals(listOf("Proton Mail", "Gmail"), Search.filter(entries, "mail", GroupFilter.All).map { it.title })
        assertEquals(listOf("GitHub", "Gmail"), Search.filter(entries, "g", GroupFilter.All).map { it.title })
        assertEquals(listOf("Bank"), Search.filter(entries, "online.bank", GroupFilter.All).map { it.title })
        assertEquals(listOf("GitHub"), Search.filter(entries, "octo", GroupFilter.All).map { it.title })
        assertEquals(emptyList<String>(), Search.filter(entries, "nothing", GroupFilter.All).map { it.title })
    }

    @Test
    fun groupFiltersNarrowTheList() {
        assertEquals(listOf("GitHub"), Search.filter(entries, "", GroupFilter.Group("Work")).map { it.title })
        assertEquals(listOf("Gmail", "Proton Mail"), Search.filter(entries, "", GroupFilter.Ungrouped).map { it.title })
        assertEquals(emptyList<String>(), Search.filter(entries, "gmail", GroupFilter.Group("Work")).map { it.title })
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
    fun pairingLinksGiveTheHubAddress() {
        val link = "tessera://pair?host=panzer.local&port=7700&hub=${"a".repeat(43)}&token=xyz"
        assertEquals("panzer.local" to 7700, Hub.inviteHost("  $link\n"))
        assertNull(Hub.inviteHost("https://example.com/?host=a&port=1"))
        assertNull(Hub.inviteHost("tessera://pair?host=panzer.local&port=0"))
        assertNull(Hub.inviteHost("tessera://pair?port=7700"))
    }
}
