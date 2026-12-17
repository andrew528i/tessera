package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.ui.screens.importGroupsLine
import dev.panzer.tessera.ui.screens.importHealthLink
import dev.panzer.tessera.ui.screens.importResultLine
import dev.panzer.tessera.ui.screens.importSummary
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FileImportResult
import uniffi.tessera.ImportResult

@RunWith(AndroidJUnit4::class)
class ImportSummaryTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun theSummarySaysOnlyWhatHappened() {
        assertEquals("Added 1 entry", importSummary(context, ImportResult(1u, 0u, 0u)))
        assertEquals("Added 3 entries, updated 2, 4 already here", importSummary(context, ImportResult(3u, 2u, 4u)))
        assertEquals("18 already here", importSummary(context, ImportResult(0u, 0u, 18u)))
        assertEquals("The backup holds nothing new", importSummary(context, ImportResult(0u, 0u, 0u)))
    }

    @Test
    fun theDoneScreenShowsOneShortLineAndOnlyRelevantHealthFindings() {
        val result = FileImportResult("id", 19u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 4u, 0u, 0u, emptyList())
        assertEquals("19 entries imported", importResultLine(context, result))
        assertEquals("4 groups", importGroupsLine(context, result))
        assertNull(importHealthLink(context, result))
        val findings = FileImportResult("id", 3u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 1u, 3u, 1u, emptyList())
        assertEquals("3 entries imported", importResultLine(context, findings))
        assertEquals("1 group", importGroupsLine(context, findings))
        assertEquals("3 weak passwords, 1 reused password · Review", importHealthLink(context, findings))
        val empty = FileImportResult("id", 0u, 0u, 0u, 0u, 0u, 0u, 2u, 0u, 0u, 0u, 0u, 0u, emptyList())
        assertEquals("The file holds nothing new", importResultLine(context, empty))
        assertNull(importGroupsLine(context, empty))
    }
}
