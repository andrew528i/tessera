package dev.panzer.tessera

import dev.panzer.tessera.ui.GroupSelection
import dev.panzer.tessera.ui.splitByGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Kind

class GroupSelectionTest {
    private fun entry(id: String, title: String, group: String? = null) = Entry(
        id = id,
        kind = Kind.LOGIN,
        title = title,
        username = null,
        urls = emptyList(),
        groupId = group,
        groupName = group,
        hasPassword = true,
        hasTotp = false,
        totpPeriod = null,
        attachments = 0u,
        modified = 0u,
        trashed = null,
        used = null,
        tags = emptyList(),
    )

    private val entries = listOf(
        entry("1", "Work mail", "work"),
        entry("2", "Home"),
        entry("3", "Bank", "money"),
        entry("4", "Work chat", "work"),
        entry("5", "Shop"),
    )

    @Test
    fun theSectionsKeepVaultOrderAndPutGeneralFirst() {
        val (inside, outside) = splitByGroup(entries, "work")
        assertEquals(listOf("Work mail", "Work chat"), inside.map { it.title })
        assertEquals(listOf("Home", "Shop", "Bank"), outside.map { it.title })
    }

    @Test
    fun membersStartTickedAndEveryToggleBecomesOneMove() {
        val selection = GroupSelection("work")
        assertTrue(selection.checked(entries[0]))
        assertFalse(selection.checked(entries[1]))
        assertEquals(emptyMap<String, String?>(), selection.moves(entries))

        selection.toggle(entries[1])
        selection.toggle(entries[0])
        selection.toggle(entries[2])
        assertEquals(mapOf("2" to "work", "1" to null, "3" to "work"), selection.moves(entries))

        selection.toggle(entries[1])
        selection.toggle(entries[0])
        selection.toggle(entries[2])
        assertEquals(emptyMap<String, String?>(), selection.moves(entries))
    }
}
