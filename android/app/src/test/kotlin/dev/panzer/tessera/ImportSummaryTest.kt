package dev.panzer.tessera

import dev.panzer.tessera.ui.screens.importSummary
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.tessera.ImportResult

class ImportSummaryTest {
    @Test
    fun theSummarySaysOnlyWhatHappened() {
        assertEquals("Added 1 entry", importSummary(ImportResult(1u, 0u, 0u)))
        assertEquals("Added 3 entries, updated 2, 4 already here", importSummary(ImportResult(3u, 2u, 4u)))
        assertEquals("18 already here", importSummary(ImportResult(0u, 0u, 18u)))
        assertEquals("The backup holds nothing new", importSummary(ImportResult(0u, 0u, 0u)))
    }
}
