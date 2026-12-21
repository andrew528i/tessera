package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class Integration5rHiddenShotsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = "correct horse battery"
    private val hidden = "quiet hidden battery"
    private val language = instrumentation.targetContext.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/integration-5r-shots/android/$language"

    @Before
    fun start() {
        assumeTrue("needs a freshly installed app", arguments.getString("fresh") != null)
        device.executeShellCommand("mkdir -p $shots/light $shots/dark")
    }

    @After
    fun leaveClean() {
        if (arguments.getString("fresh") == null) return
        runBlocking {
            runCatching { app.settings.setTheme(ThemeMode.SYSTEM) }
            runCatching { app.vault.unlock(password) }
            runCatching { app.vault.enter() }
            runCatching { app.vault.reset(password) }
        }
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            val visible = device.findObjects(androidx.test.uiautomator.By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")
            throw AssertionError("\"$tag\" did not appear, visible: $visible", timeout)
        }
    }

    private fun type(tag: String, text: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(text)
    }

    private fun hideKeyboard() {
        val activity = compose.activity
        activity.runOnUiThread {
            activity.currentFocus?.clearFocus()
            val imm = activity.getSystemService(android.view.inputmethod.InputMethodManager::class.java)
            imm.hideSoftInputFromWindow(activity.window.decorView.windowToken, 0)
        }
        compose.waitForIdle()
    }

    private fun capture(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(400)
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

    private fun unpaired() {
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) {
                if (app.vault.stage.value != Stage.Unlocked) app.vault.unlock(password)
                app.vault.enter()
                app.vault.reset(password)
            }
        }
    }

    @Test
    fun captureTheHiddenCreationOptionAndUnlockInBothThemes() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            unpaired()
            waitFor("createVault")
            compose.onNodeWithTag("createVault").performClick()
            waitFor("newPassword")
            type("newPassword", password)
            type("repeatPassword", password)
            type("deviceName", "Quiet phone")
            compose.onNodeWithTag("hiddenToggle").performScrollTo().performClick()
            waitFor("hiddenPassword")
            type("hiddenPassword", hidden)
            type("hiddenRepeat", hidden)
            compose.onNodeWithTag("create").assertIsEnabled()
            hideKeyboard()
            Thread.sleep(300)
            capture(folder, "create-hidden")
            compose.onNodeWithTag("create").performScrollTo().performClick()
            waitFor("bring")
            compose.onNodeWithTag("bringSkip").performClick()
            waitFor("setup")
            compose.onNodeWithTag("setupDone").performScrollTo().performClick()
            waitFor("entries")
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            capture(folder, "unlock")
            compose.onNodeWithTag("password").performTextInput(hidden)
            compose.onNodeWithTag("unlock").performClick()
            waitFor("entries")
            assertTrue("the hidden space opens with its password", app.vault.isHidden())
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unpaired()
        }
    }
}
