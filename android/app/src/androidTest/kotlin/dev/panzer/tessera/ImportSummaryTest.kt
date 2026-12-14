package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.ui.screens.importSummary
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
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
}
