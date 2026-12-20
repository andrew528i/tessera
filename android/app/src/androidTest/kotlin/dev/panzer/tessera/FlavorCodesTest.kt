package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FlavorCodesTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/play-flavor-codes-shots"
    private val full = BuildConfig.FLAVOR == "full"

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Flavor phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password)
                    app.vault.enter()
                }
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(compose)

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear", timeout)
        }
    }

    private fun click(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performClick()
    }

    private fun clickScrolled(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun scrollTo(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo()
        compose.waitForIdle()
    }

    private fun capture(name: String) {
        shell("mkdir -p $root")
        Thread.sleep(350)
        shell("screencap -p $root/$name")
        assertTrue("cannot write $name", shell("ls $root/$name").contains(name))
    }

    @Test
    fun permissionRowsMatchTheStoreFlavor() {
        click("settings")
        waitFor("permissions")
        clickScrolled("permissions")
        waitFor("permissionsSummary")

        assertEquals(full, compose.exists("permission:codes"))
        assertEquals(full, compose.exists("permission:sms"))
        assertEquals(full, compose.exists("permission:notifications"))
        val codesTitle = app.getString(R.string.setup_codes_title)
        val smsTitle = app.getString(R.string.setup_sms_title)
        assertEquals(full, compose.onAllNodes(hasText(codesTitle), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        assertEquals(full, compose.onAllNodes(hasText(smsTitle), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        if (full) scrollTo("permission:notifications") else scrollTo("permission:camera")
        capture("$language.png")
    }
}
