package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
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
class Wave8W10ShotsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val size = if (app.resources.configuration.fontScale > 1f) "large" else "default"
    private val shots = "/sdcard/Download/wave-8-w10-shots/$size"
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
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
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    @After
    fun leaveClean() {
        runBlocking { runCatching { app.settings.setTheme(ThemeMode.SYSTEM) } }
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun capture(folder: String, name: String, settle: Long = 400) {
        compose.waitForIdle()
        Thread.sleep(settle)
        device.executeShellCommand("mkdir -p $shots/$folder")
        device.executeShellCommand("screencap -p $shots/$folder/$name.png")
        assertTrue("cannot write $name", device.executeShellCommand("ls $shots/$folder/$name.png").contains(name))
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        compose.waitForIdle()
    }

    private fun hideKeyboard() {
        val activity = compose.activity
        activity.runOnUiThread {
            activity.currentFocus?.clearFocus()
            activity.getSystemService(android.view.inputmethod.InputMethodManager::class.java).hideSoftInputFromWindow(activity.window.decorView.windowToken, 0)
        }
        Thread.sleep(400)
    }

    @Test
    fun captureInteractionStates() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Figma", false),
                    FieldValue("username", "anna.schmidt@example.com", false),
                    FieldValue("password", "violet-harbor-27", true),
                    FieldValue("urls", "https://www.figma.com", false),
                ),
                null,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Fastmail", false),
                    FieldValue("username", "anna@fastmail.com", false),
                    FieldValue("password", "quiet-lantern-81", true),
                    FieldValue("urls", "https://www.fastmail.com", false),
                ),
                null,
            )
        }
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:Figma")

            compose.onNodeWithTag("search").performClick()
            compose.onNodeWithTag("search").performTextInput("f")
            waitFor("clearSearch")
            capture(folder, "01-search-typing")
            compose.onNodeWithTag("clearSearch").performClick()
            hideKeyboard()

            waitFor("entry:Figma")
            compose.onNodeWithTag("entry:Figma").performSemanticsAction(SemanticsActions.OnLongClick)
            waitFor("hold:select")
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            capture(folder, "02-selection-one")
            compose.onNodeWithTag("entry:Figma").performClick()
            capture(folder, "03-selection-none")
            compose.onNodeWithTag("selectionClose").performClick()
            waitFor("titleText")

            compose.onNodeWithTag("entry:Figma").performClick()
            waitFor("field:password")
            compose.onNode(hasTestTag("fieldCopy") and hasAnyAncestor(hasTestTag("field:password")), useUnmergedTree = true).performClick()
            capture(folder, "04-details-copied", settle = 250)
            compose.onNodeWithTag("back").performClick()
            waitFor("settings")

            compose.onNodeWithTag("settings").performClick()
            waitFor("syncNow")
            capture(folder, "05-settings-toggles")
            compose.onNodeWithTag("back").performClick()
            waitFor("lock")

            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            compose.onNodeWithTag("password").performTextInput("not the password")
            compose.onNodeWithTag("password").performImeAction()
            waitFor("unlockError")
            hideKeyboard()
            capture(folder, "06-unlock-wrong")
            runBlocking {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            waitFor("entries")
        }
    }
}
