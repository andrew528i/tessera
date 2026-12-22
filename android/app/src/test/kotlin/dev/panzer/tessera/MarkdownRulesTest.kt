package dev.panzer.tessera

import dev.panzer.tessera.ui.MARKDOWN_DETECTED
import dev.panzer.tessera.ui.MARKDOWN_OFF
import dev.panzer.tessera.ui.MARKDOWN_ON
import dev.panzer.tessera.ui.screens.EditRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Field
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.OptionValue

class MarkdownRulesTest {
    private fun item(options: List<OptionValue>, markdown: Boolean, notesProtected: Boolean = false): ItemDetails {
        val entry = Entry(
            id = "1",
            kind = Kind.NOTE,
            title = "Plan",
            username = null,
            urls = emptyList(),
            groupId = null,
            groupName = null,
            hasPassword = false,
            hasTotp = false,
            totpPeriod = null,
            attachments = 0u,
            modified = 0u,
            trashed = null,
            used = null,
            tags = emptyList(),
        )
        return ItemDetails(entry, listOf(Field("notes", "# Plan\n- one", notesProtected)), emptyList(), 0u, "rev", options, markdown)
    }

    @Test
    fun aStaleDetectedOptionIsShownAsPlainUntilTheNoteTextChanges() {
        val details = item(listOf(OptionValue("option.markdown", MARKDOWN_DETECTED)), markdown = false)
        val draft = EditRules.fromItem(details)
        assertEquals(MARKDOWN_DETECTED, draft.originalMarkdown)
        assertFalse("the core says the detected option is stale", draft.markdownResolved)
        assertFalse(EditRules.markdownOn(draft.originalMarkdown, draft.markdown, draft.markdownResolved, detected = true, notesChanged = false))
        assertFalse(EditRules.markdownDetected(draft.originalMarkdown, draft.markdown, draft.markdownResolved, detected = true, notesChanged = false))
        assertTrue("editing the body reruns detection live", EditRules.markdownOn(draft.originalMarkdown, draft.markdown, draft.markdownResolved, detected = true, notesChanged = true))
        assertTrue(EditRules.markdownDetected(draft.originalMarkdown, draft.markdown, draft.markdownResolved, detected = true, notesChanged = true))
    }

    @Test
    fun aNoteWithoutAnOptionShowsPlainUntilSwitchedOnOrEdited() {
        val details = item(emptyList(), markdown = false)
        val draft = EditRules.fromItem(details)
        assertEquals(null, draft.originalMarkdown)
        assertFalse(EditRules.markdownOn(null, null, resolved = false, detected = true, notesChanged = false))
        assertFalse(EditRules.markdownDetected(null, null, resolved = false, detected = true, notesChanged = false))
        assertTrue(EditRules.markdownOn(null, null, resolved = false, detected = true, notesChanged = true))
    }

    @Test
    fun anExplicitChoiceAlwaysWinsOverDetection() {
        assertTrue(EditRules.markdownOn(MARKDOWN_ON, null, resolved = true, detected = false, notesChanged = true))
        assertFalse(EditRules.markdownOn(MARKDOWN_OFF, null, resolved = false, detected = true, notesChanged = true))
        assertFalse(EditRules.markdownDetected(MARKDOWN_ON, null, resolved = true, detected = true, notesChanged = false))
        assertTrue(EditRules.markdownBase(MARKDOWN_ON, false, false, true))
        assertFalse(EditRules.markdownBase(MARKDOWN_OFF, true, true, true))
        assertTrue(EditRules.markdownOn(MARKDOWN_DETECTED, MARKDOWN_ON, resolved = true, detected = true, notesChanged = false))
    }

    @Test
    fun aProtectedNoteIsMarkedForMaskingInTheEditor() {
        val draft = EditRules.fromItem(item(listOf(OptionValue("option.markdown", MARKDOWN_ON)), markdown = true, notesProtected = true))
        assertTrue(draft.notesProtected)
    }
}
