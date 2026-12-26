package dev.panzer.tessera

import android.graphics.Bitmap
import androidx.activity.BackEventCompat
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.swipe
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import java.io.File
import kotlin.math.abs
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class InteractionsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0
        private var secureScreen = false

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                secureScreen = app.settings.values.first().secureScreen
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }

        override fun after() {
            runBlocking {
                app.settings.setSetupSeen(setupSeen)
                app.settings.setSecureScreen(secureScreen)
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun hideKeyboard() {
        val activity = compose.activity
        activity.runOnUiThread {
            activity.currentFocus?.clearFocus()
            activity.getSystemService(android.view.inputmethod.InputMethodManager::class.java).hideSoftInputFromWindow(activity.window.decorView.windowToken, 0)
        }
        Thread.sleep(400)
    }

    private fun login(title: String) = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(FieldValue("title", title, false), FieldValue("username", "anna", false), FieldValue("password", "violet-harbor-27", true)),
            null,
        )
    }

    @Test
    fun backClearsTheSearchBeforeLeavingTheVault() {
        val title = "Back ${System.nanoTime() % 100_000}"
        login(title)
        waitFor("entry:$title")
        compose.onNodeWithTag("search").performClick()
        compose.onNodeWithTag("search").performTextInput(title)
        compose.onNodeWithTag("search").performImeAction()
        hideKeyboard()
        device.pressBack()
        compose.waitUntil(10_000) { app.filters.query.value.isEmpty() }
        waitFor("entries")
        assertTrue("the vault stays open after Back cleared the search", compose.activity.lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED))
    }

    @Test
    fun selectionActionsWaitForASelectedEntry() {
        val title = "Pick ${System.nanoTime() % 100_000}"
        login(title)
        waitFor("entry:$title")
        compose.onNodeWithTag("entry:$title").performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("hold:select")
        compose.onNodeWithTag("hold:select").performClick()
        waitFor("selectionMove")
        compose.onNodeWithTag("selectionMove").assertIsEnabled()
        compose.onNodeWithTag("selectionTrash").assertIsEnabled()
        compose.onNodeWithTag("entry:$title").performClick()
        compose.waitForIdle()
        compose.onNodeWithTag("selectionMove").assertIsNotEnabled()
        compose.onNodeWithTag("selectionTrash").assertIsNotEnabled()
        compose.onNodeWithTag("selectionTrash").performClick()
        compose.waitForIdle()
        assertTrue("nothing went to the trash", runBlocking { app.vault.trashed() }.none { it.title == title })
        compose.onNodeWithTag("selectionClose").performClick()
    }

    @Test
    fun aSettingsRowTogglesItsSwitch() {
        val before = runBlocking { app.settings.values.first().secureScreen }
        waitFor("settings")
        compose.onNodeWithTag("settings").performClick()
        waitFor("secureToggle")
        val title = app.getString(R.string.settings_block_screenshots)
        compose.onNode(hasText(title)).performScrollTo().performClick()
        compose.waitUntil(10_000) { runBlocking { app.settings.values.first().secureScreen } != before }
        compose.onNode(hasText(title)).performClick()
        compose.waitUntil(10_000) { runBlocking { app.settings.values.first().secureScreen } == before }
    }

    @Test
    fun typingAgainClearsTheWrongPasswordMessage() {
        waitFor("lock")
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput("not the password")
        compose.onNodeWithTag("password").performImeAction()
        waitFor("unlockError")
        compose.onNodeWithTag("password").performTextInput("x")
        compose.waitUntil(5_000) { !compose.exists("unlockError") }
        runBlocking {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
        waitFor("entries")
    }

    @Test
    fun aSidewaysSwipeSwitchesTheJournalAreas() {
        val mark = "swipe check ${System.nanoTime()}"
        Diagnostics.log("sync", "$mark reached nobody")
        waitFor("settings")
        compose.onNodeWithTag("settings").performClick()
        waitFor("syncNow")
        compose.onNodeWithTag("journal").performScrollTo().performClick()
        waitFor("logArea:all")
        compose.onNodeWithTag("logArea:all").assertIsSelected()
        shot("journal-all")
        swipeRows { swipe(Offset(width * 0.8f, height / 3f), Offset(width * 0.2f, height / 3f), durationMillis = 250) }
        waitSelected("import")
        swipeRows { swipe(Offset(width * 0.8f, height / 3f), Offset(width * 0.2f, height / 3f), durationMillis = 250) }
        swipeRows { swipe(Offset(width * 0.8f, height / 3f), Offset(width * 0.2f, height / 3f), durationMillis = 250) }
        waitSelected("technical")
        compose.waitUntil(5_000) { compose.onAllNodes(hasText(mark, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        shot("journal-technical")
        swipeRows { swipe(Offset(width * 0.2f, height / 3f), Offset(width * 0.8f, height / 3f), durationMillis = 250) }
        waitSelected("sync")
        assertTrue("the raw record belongs to the technical area only", compose.onAllNodes(hasText(mark, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
    }

    private fun waitSelected(area: String) {
        try {
            compose.waitUntil(5_000) { compose.onAllNodes(hasTestTag("logArea:$area") and isSelected(), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the swipe did not select \"$area\", the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun shot(name: String) {
        Thread.sleep(300)
        device.executeShellCommand("mkdir -p $FRAMES")
        device.executeShellCommand("screencap -p $FRAMES/$name.png")
    }

    private fun swipeRows(gesture: TouchInjectionScope.() -> Unit) {
        compose.onNodeWithTag("journalRows").performTouchInput(gesture)
        compose.waitForIdle()
    }

    private fun detailsDuringBack(frame: String, steps: List<() -> Unit>): Pair<Float, Float> {
        val title = "Slide ${System.nanoTime() % 100_000}"
        login(title)
        waitFor("entry:$title")
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("title")
        compose.waitForIdle()
        val resting = compose.onNodeWithTag("title").fetchSemanticsNode().boundsInRoot
        compose.mainClock.autoAdvance = false
        try {
            steps.forEach { step ->
                instrumentation.runOnMainSync(step)
                repeat(3) { compose.mainClock.advanceTimeByFrame() }
            }
            compose.mainClock.advanceTimeBy(150)
            val moving = compose.onNodeWithTag("title").fetchSemanticsNode().boundsInRoot
            val image = compose.onRoot().captureToImage().asAndroidBitmap()
            File(app.getExternalFilesDir(null), "$frame.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
            return (moving.left - resting.left) to moving.width / resting.width
        } finally {
            compose.mainClock.autoAdvance = true
            compose.waitForIdle()
        }
    }

    @Test
    fun backFromDetailsSlidesTheEntryAway() {
        val (moved, scale) = detailsDuringBack("back-button", listOf { compose.activity.onBackPressedDispatcher.onBackPressed() })
        assertTrue("the details slide to the right on Back, moved $moved px", moved > 100f)
        assertTrue("the details keep their size while they slide, scaled $scale", abs(scale - 1f) < 0.02f)
        waitFor("entries")
    }

    @Test
    fun aBackGestureFromDetailsSlidesTheEntryAway() {
        val dispatcher = { compose.activity.onBackPressedDispatcher }
        val (moved, scale) = detailsDuringBack(
            "back-gesture",
            listOf(
                { dispatcher().dispatchOnBackStarted(BackEventCompat(10f, 1500f, 0f, BackEventCompat.EDGE_LEFT)) },
                { dispatcher().dispatchOnBackProgressed(BackEventCompat(100f, 1500f, 0.1f, BackEventCompat.EDGE_LEFT)) },
                { dispatcher().dispatchOnBackProgressed(BackEventCompat(200f, 1500f, 0.2f, BackEventCompat.EDGE_LEFT)) },
                { dispatcher().dispatchOnBackProgressed(BackEventCompat(300f, 1500f, 0.3f, BackEventCompat.EDGE_LEFT)) },
                { dispatcher().onBackPressed() },
            ),
        )
        assertTrue("the details slide to the right after a back gesture, moved $moved px", moved > 100f)
        assertTrue("the details keep their size after a back gesture instead of shrinking away, scaled $scale", abs(scale - 1f) < 0.02f)
        waitFor("entries")
    }

    private companion object {
        const val FRAMES = "/sdcard/Download/wave-8-w10-back"
    }
}
