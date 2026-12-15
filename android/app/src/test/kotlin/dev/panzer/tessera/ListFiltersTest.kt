package dev.panzer.tessera

import dev.panzer.tessera.ui.ListFilters
import dev.panzer.tessera.ui.components.ALL_GROUPS
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ListFiltersTest {
    private fun narrowed() = ListFilters().apply {
        query.value = "git"
        group.value = "work"
        tag.value = "TOTP"
    }

    @Test
    fun theListStartsOverAfterBeingAwayForTheAutoLockTime() {
        val filters = narrowed()
        filters.hidden(now = 1_000)
        filters.shown(now = 181_000, after = 180_000)
        assertEquals("", filters.query.value)
        assertEquals(ALL_GROUPS, filters.group.value)
        assertNull(filters.tag.value)
    }

    @Test
    fun aShortLookAwayKeepsTheSearchAndTheFilters() {
        val filters = narrowed()
        filters.hidden(now = 1_000)
        filters.shown(now = 180_999, after = 180_000)
        assertEquals("git", filters.query.value)
        assertEquals("work", filters.group.value)
        assertEquals("TOTP", filters.tag.value)
    }

    @Test
    fun onlyTimeOutOfSightCounts() {
        val filters = narrowed()
        filters.shown(now = 500_000, after = 180_000)
        assertEquals("starting up is no return", "git", filters.query.value)
        filters.hidden(now = 1_000)
        filters.shown(now = 2_000, after = 180_000)
        filters.shown(now = 500_000, after = 180_000)
        assertEquals("a second start without leaving again does not count the old absence", "git", filters.query.value)
    }
}
