package dev.panzer.tessera

import dev.panzer.tessera.autofill.MatchResult
import dev.panzer.tessera.autofill.SaveDestination
import dev.panzer.tessera.autofill.SaveDestinations
import dev.panzer.tessera.autofill.Target
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind

class SaveDestinationTest {
    private fun entry(id: String, title: String, username: String?, url: String, group: String? = null, groupName: String? = null) = Entry(
        id = id,
        kind = Kind.LOGIN,
        title = title,
        username = username,
        urls = listOf(url),
        groupId = group,
        groupName = groupName,
        hasPassword = true,
        hasTotp = false,
        totpPeriod = null,
        attachments = 0u,
        modified = 0u,
        trashed = null,
        used = null,
        tags = emptyList(),
    )

    private val groups = listOf(GroupInfo("work", "Work", 1u), GroupInfo("home", "Home", 0u))
    private val target = Target("github.com", null)
    private val entries = listOf(
        entry("1", "GitHub", "work@example.com", "https://github.com", "work", "Work"),
        entry("2", "GitHub personal", "home@example.com", "https://github.com", null),
        entry("3", "Other", "me@example.com", "https://example.org", "home", "Home"),
    )

    @Test
    fun aMatchedLoginUpdatesThatLoginInItsGroup() {
        val chosen = SaveDestinations.choose(MatchResult("1", "GitHub", "the login belongs to this target", 2), entries, groups, target, null, locked = false, login = "work@example.com")
        assertEquals(SaveDestination.Update("1", "GitHub", "work"), chosen)
    }

    @Test
    fun aNewLoginTakesTheGroupOfAnotherLoginOfTheSite() {
        val chosen = SaveDestinations.choose(null, entries, groups, target, "home", locked = false, login = "new@example.com")
        assertEquals(SaveDestination.New("work"), chosen)
    }

    @Test
    fun aNewLoginFallsBackToTheLastPickedGroupThenGeneral() {
        val elsewhere = Target("gitlab.com", null)
        assertEquals(SaveDestination.New("home"), SaveDestinations.choose(null, entries, groups, elsewhere, "home", locked = false, login = ""))
        assertEquals(SaveDestination.New(null), SaveDestinations.choose(null, entries, groups, elsewhere, "gone", locked = false, login = ""))
    }

    @Test
    fun aMissingMatchFallsBackToANewLogin() {
        val chosen = SaveDestinations.choose(MatchResult("9", "Gone", "the login belongs to this target", 0), entries, groups, target, null, locked = false, login = "")
        assertEquals(SaveDestination.New("work"), chosen)
    }

    @Test
    fun aLockedSheetMatchesByTheSameLoginAndKeepsTheGroup() {
        assertEquals("1", SaveDestinations.lockedMatch(entries, target, "WORK@example.com")?.id)
        assertEquals(null, SaveDestinations.lockedMatch(entries, target, "unknown@example.com"))
        assertEquals(null, SaveDestinations.lockedMatch(entries, target, ""))
        assertEquals(
            SaveDestination.Update("1", "GitHub", "work"),
            SaveDestinations.choose(null, entries, groups, target, null, locked = true, login = "work@example.com"),
        )
        assertEquals(
            SaveDestination.New("work"),
            SaveDestinations.choose(null, entries, groups, target, "home", locked = true, login = "new@example.com"),
        )
    }

    @Test
    fun onlyExistingEntriesAndGroupsAreValidDestinations() {
        assertTrue(SaveDestinations.valid(SaveDestination.Update("1", "GitHub", "work"), entries, groups))
        assertFalse(SaveDestinations.valid(SaveDestination.Update("gone", "Gone", null), entries, groups))
        assertTrue(SaveDestinations.valid(SaveDestination.New("home"), entries, groups))
        assertTrue(SaveDestinations.valid(SaveDestination.New(null), entries, groups))
        assertFalse(SaveDestinations.valid(SaveDestination.New("gone"), entries, groups))
    }

    @Test
    fun aLoginOfAnAppThatVerifiesTheSiteIsRelatedToTheWebSignIn() {
        val app = entry("4", "Ostrovok", "me@example.com", "androidapp://com.example.mobile")
        val site = Target("ostrovok.ru", null)
        val verified = { pkg: String -> if (pkg == "com.example.mobile") listOf("ostrovok.ru") else emptyList<String>() }
        assertEquals(listOf("4"), SaveDestinations.related(listOf(app) + entries, site, verified).map { it.id })
        assertEquals(emptyList<String>(), SaveDestinations.related(listOf(app) + entries, site).map { it.id })
    }

    @Test
    fun aLockedSaveWithoutTheVaultStillFindsTheLoginOfTheSameUser() {
        val target = Target("github.com", null)
        assertEquals("1", SaveDestinations.lockedMatch(entries, target, "WORK@example.com")?.id)
        assertEquals(null, SaveDestinations.lockedMatch(entries, target, "someone@example.com"))
    }

    @Test
    fun aNewLoginOffersANewGroupEvenWhenTheVaultHasNoCustomGroups() {
        assertTrue("a new login can create its first group", SaveDestinations.offersGroupChoice(SaveDestination.New(null), locked = false, groups = emptyList()))
        assertTrue("a new login offers the existing groups", SaveDestinations.offersGroupChoice(SaveDestination.New("work"), locked = false, groups = groups))
        assertFalse("a locked save never creates a group", SaveDestinations.offersGroupChoice(SaveDestination.New(null), locked = true, groups = emptyList()))
        assertFalse("updating a login keeps its group", SaveDestinations.offersGroupChoice(SaveDestination.Update("1", "GitHub", "work"), locked = false, groups = groups))
    }

    @Test
    fun theRelatedLoginsOfASecondAccountAreOfferedForUpdate() {
        val found = MatchResult(null, null, "a different login of this site", 2)
        assertEquals(SaveDestination.New("work"), SaveDestinations.choose(found, entries, groups, target, null, locked = false, login = "third@example.com"))
        assertEquals(listOf("1", "2"), SaveDestinations.related(entries, target).map { it.id })
    }
}
