package dev.panzer.tessera

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.ui.screens.RecentPasswordsList
import dev.panzer.tessera.ui.screens.RecentPasswordsSection
import dev.panzer.tessera.ui.theme.TesseraTheme
import dev.panzer.tessera.ui.theme.ThemeMode
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class RecentPasswordsTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication

    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun exists(tag: String) =
        compose.onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun anEmptyListSaysSoInsteadOfAHeadingOverNothing() {
        compose.setContent {
            TesseraTheme(ThemeMode.LIGHT) {
                RecentPasswordsList(items = emptyList(), onUse = null, onCopy = {})
            }
        }
        assertTrue("the heading is drawn", exists("recentHeading"))
        assertTrue("the empty list says there is nothing yet", exists("recentEmpty"))
        compose.onNodeWithText(app.getString(R.string.recent_passwords_empty)).assertIsDisplayed()
        assertTrue("the heading of the card section is not used here", !exists("recentSectionHeading"))
    }

    @Test
    fun anEmptySectionIsNotDrawnAtAll() {
        compose.setContent {
            TesseraTheme(ThemeMode.LIGHT) {
                RecentPasswordsSection(items = emptyList(), onUse = null, onCopy = {})
            }
        }
        assertTrue("an empty section stays out of the sheet", !exists("recentSectionHeading"))
    }
}
