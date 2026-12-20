package dev.panzer.tessera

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
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class Wave5JShotsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = "correct horse battery"
    private val hidden = "quiet hidden battery"
    private val language = instrumentation.targetContext.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/wave-5-j-shots/$language"

    @Before
    fun start() {
        assumeTrue("needs a freshly installed app", arguments.getString("fresh") != null)
        device.executeShellCommand("mkdir -p $shots")
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear", timeout)
        }
    }

    private fun type(tag: String, text: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(text)
    }

    private fun capture(name: String) {
        compose.waitForIdle()
        Thread.sleep(350)
        device.executeShellCommand("screencap -p $shots/$name")
        assertTrue("cannot write $name", device.executeShellCommand("ls $shots/$name").contains(name))
    }

    @Test
    fun captureCreationOptionUnlockAndWarning() {
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) {
                if (app.vault.stage.value != Stage.Unlocked) app.vault.unlock(password)
                app.vault.enter()
                app.vault.reset(password)
            }
        }
        waitFor("createVault")
        compose.onNodeWithTag("createVault").performClick()
        waitFor("newPassword")
        type("newPassword", password)
        type("repeatPassword", password)
        compose.onNodeWithTag("hiddenToggle").performScrollTo().performClick()
        waitFor("hiddenPassword")
        type("hiddenPassword", hidden)
        type("hiddenRepeat", hidden)
        type("deviceName", "Hidden phone")
        compose.onNodeWithTag("create").assertIsEnabled()
        device.pressBack()
        compose.waitForIdle()
        device.waitForIdle()
        capture("create-hidden.png")
        compose.onNodeWithTag("create").performClick()
        waitFor("bring")
        compose.onNodeWithTag("bringSkip").performClick()
        waitFor("setup")
        compose.onNodeWithTag("setupDone").performScrollTo().performClick()
        waitFor("entries")
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        capture("unlock.png")
        compose.onNodeWithTag("password").performTextInput(hidden)
        compose.onNodeWithTag("unlock").performClick()
        waitFor("entries")
        runBlocking {
            repeat(65) { index ->
                app.vault.create(
                    uniffi.tessera.Kind.LOGIN,
                    listOf(uniffi.tessera.FieldValue("title", "Hidden ${index + 1}", false)),
                    null,
                )
            }
            app.vault.reload()
        }
        compose.waitUntil(30_000) { compose.exists("hiddenWarning") }
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        runBlocking {
            app.vault.unlock(password)
            app.vault.enter()
            app.vault.reset(password)
        }
    }
}
