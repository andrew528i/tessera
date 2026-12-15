package dev.panzer.tessera

import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.visible
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind
import uniffi.tessera.Tag

class SearchTest {
    private fun entry(id: String, title: String, username: String? = null, url: String? = null, group: String? = null, tags: List<Tag> = emptyList(), kind: Kind = Kind.LOGIN) = Entry(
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
    fun recentlyUsedEntriesComeFirstAndBreakTiesBetweenEqualMatches() {
        val used = entries.map { entry ->
            when (entry.title) {
                "Proton Mail" -> entry.copy(used = 2_000u)
                "Gmail" -> entry.copy(used = 3_000u)
                else -> entry
            }
        }
        assertEquals(listOf("Gmail", "Proton Mail", "Bank", "GitHub"), Search.filter(used, "", GroupFilter.All, now = 10_000).map { it.title })
        assertEquals(listOf("Gmail", "Proton Mail"), Search.filter(used, "me@", GroupFilter.All, now = 10_000).map { it.title })
        assertEquals("a better match still beats a more recent one", listOf("Proton Mail", "Gmail"), Search.filter(used, "mail", GroupFilter.All, now = 10_000).map { it.title })
    }

    @Test
    fun aNewOrChangedEntryComesFirstUntilAMonthPassesWithoutTouchingIt() {
        val month = Search.RECENT_MILLIS
        val now = 3 * month
        val touched = entries.map { entry ->
            when (entry.title) {
                "Proton Mail" -> entry.copy(modified = (now - 60_000).toULong())
                "Gmail" -> entry.copy(modified = (now - month - 1).toULong(), used = (now - month - 1).toULong())
                "GitHub" -> entry.copy(modified = (now - 3_600_000).toULong(), used = (now - 120_000).toULong())
                else -> entry
            }
        }
        assertEquals(listOf("Proton Mail", "GitHub", "Bank", "Gmail"), Search.filter(touched, "", GroupFilter.All, now = now).map { it.title })
        assertEquals("a month later everything is alphabetical again", listOf("Bank", "GitHub", "Gmail", "Proton Mail"), Search.filter(touched, "", GroupFilter.All, now = now + month).map { it.title })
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
    fun peerAddressesSplitIntoHostAndPort() {
        assertEquals("panzer.local" to 7700, Addresses.split("panzer.local:7700"))
        assertEquals("fe80::1" to 7700, Addresses.split("[fe80::1]:7700"))
        assertEquals("10.0.2.2" to 17710, Addresses.split(" 10.0.2.2:17710 "))
        assertNull(Addresses.split("panzer.local"))
        assertNull(Addresses.split("panzer.local:0"))
        assertNull(Addresses.split(":7700"))
    }

    @Test
    fun tagsFilterAcrossGroupsAndMatchTheirNames() {
        val tagged = entries + listOf(
            entry("5", "Wi-Fi HomeNet", url = "androidapp://com.android.settings", tags = listOf(Tag.WIFI)),
            entry("6", "Office", group = "Work", tags = listOf(Tag.WIFI, Tag.TOTP)),
            entry("7", "Recipes", tags = listOf(Tag.NOTE)),
        )
        assertEquals(listOf("Office", "Wi-Fi HomeNet"), Search.filter(tagged, "", GroupFilter.All, Tag.WIFI).map { it.title })
        assertEquals(listOf("Office"), Search.filter(tagged, "", GroupFilter.Group("Work"), Tag.WIFI).map { it.title })
        assertEquals(listOf("Office"), Search.filter(tagged, "off", GroupFilter.All, Tag.WIFI).map { it.title })
        assertEquals("the title match comes first", listOf("Wi-Fi HomeNet", "Office"), Search.filter(tagged, "wi-fi", GroupFilter.All).map { it.title })
        assertEquals(listOf("Office", "Wi-Fi HomeNet"), Search.filter(tagged, "wifi", GroupFilter.All).map { it.title })
        assertEquals(listOf("Office"), Search.filter(tagged, "2fa", GroupFilter.All).map { it.title })
        assertEquals(listOf("Office"), Search.filter(tagged, "totp", GroupFilter.All).map { it.title })
        assertEquals(listOf("Recipes"), Search.filter(tagged, "note", GroupFilter.All).map { it.title })
        assertEquals("one letter is too little to mean a tag", false, Search.filter(tagged, "n", GroupFilter.All).any { it.title == "Recipes" })
        assertEquals(Tag.entries.size, Tag.entries.map(Tags::name).toSet().size)
    }

    @Test
    fun tagsMatchByTheirTranslatedNamesToo() {
        val tagged = entries + listOf(entry("5", "Visa", tags = listOf(Tag.CARD)), entry("6", "Router", tags = listOf(Tag.WIFI)))
        val russian = mapOf(Tag.CARD to "Карта", Tag.WIFI to "Wi-Fi")
        assertEquals(listOf("Visa"), Search.filter(tagged, "карт", GroupFilter.All, label = { russian[it] }).map { it.title })
        assertEquals("the English name keeps working", listOf("Visa"), Search.filter(tagged, "card", GroupFilter.All, label = { russian[it] }).map { it.title })
        assertEquals(emptyList<String>(), Search.filter(tagged, "карт", GroupFilter.All).map { it.title })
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
