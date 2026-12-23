package dev.panzer.tessera

import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.components.LocalVeil
import dev.panzer.tessera.ui.components.Veil
import dev.panzer.tessera.ui.screens.ItemScreen
import dev.panzer.tessera.ui.theme.TesseraTheme
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class FirstFrameTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = arguments.getString("password")
    private val link = arguments.getString("link")

    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private fun exists(tag: String) =
        compose.onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    @Before
    fun unlocked() {
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "First frame")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
    }

    @After
    fun clean() {
        runBlocking {
            app.vault.entries.value.filter { it.title.startsWith("First frame") }.forEach { runCatching { app.vault.purge(it.id) } }
        }
    }

    @Test
    fun theOneTimeCodeAndItsProgressAreThereInTheVeryFirstFrame() {
        val id = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "First frame code", false),
                    FieldValue("username", "octocat", false),
                    FieldValue("password", "secret-pass-1", true),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                ),
                null,
            )
        }
        runBlocking { app.vault.preloadItem(id) }
        val veil = Veil()
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalVeil provides veil) {
                TesseraTheme(ThemeMode.DARK) {
                    ItemScreen(id = id, onBack = {}, onEdit = {}, onHistory = {}, onMessage = {}, onUndoable = { _, _ -> })
                }
            }
        }
        assertTrue("the entry is drawn in the very first frame", exists("title"))
        assertTrue("the one-time code is in the very first frame", exists("totpCode"))
        assertTrue("the code progress is in the very first frame", exists("totpCountdown"))
        val shown = compose.onNodeWithTag("totpCode", useUnmergedTree = true).fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text].joinToString("") { it.text }
        val before = runBlocking { app.vault.totp(id) }.code
        assertTrue("the first frame carries a code: $shown", Regex("""\d{3} \d{3}""").matches(shown))
        assertTrue("the code belongs to this entry", shown == dev.panzer.tessera.ui.spacedCode(before) || shown.replace(" ", "") == before)
        compose.mainClock.autoAdvance = true
    }

    @Test
    fun anEntryWithoutAPreloadDrawsItsFrameWithoutWaitingForTheVault() {
        val id = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "First frame later", false),
                    FieldValue("username", "octocat", false),
                    FieldValue("password", "secret-pass-2", true),
                ),
                null,
            )
        }
        val veil = Veil()
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalVeil provides veil) {
                TesseraTheme(ThemeMode.DARK) {
                    ItemScreen(id = id, onBack = {}, onEdit = {}, onHistory = {}, onMessage = {}, onUndoable = { _, _ -> })
                }
            }
        }
        assertTrue("the screen draws its back button at once", exists("back"))
        assertTrue("the entry is loaded off the main thread, not in the first frame", !exists("title"))
        compose.mainClock.autoAdvance = true
        compose.waitUntil(10_000) { exists("title") }
    }

    @Test
    fun lockingDropsThePreloadedEntry() {
        val id = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "First frame locked", false),
                    FieldValue("password", "secret-pass-3", true),
                ),
                null,
            )
        }
        runBlocking { app.vault.preloadItem(id) }
        assertTrue("the entry is preloaded", app.vault.cachedOpening(id) != null)
        runBlocking { app.vault.lock() }
        assertTrue("locking drops the preloaded entry", app.vault.cachedOpening(id) == null)
        runBlocking {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
    }
}
