package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.printToString
import androidx.compose.ui.semantics.SemanticsActions
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.BrowserAutofill
import dev.panzer.tessera.data.BrowserAutofillState
import dev.panzer.tessera.data.BrowserAutofillStatus
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class BrowserHintTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()
    private var setupSeen = 0

    private val unlocked = object : ExternalResource() {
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
        }

        override fun after() {
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(LeavesNoEntries()).around(compose)

    @After
    fun cleanup() {
        BrowserAutofill.overrideForTests = null
        runBlocking { app.settings.setBrowserHintDismissed(false) }
    }

    private fun status(state: BrowserAutofillState, id: String = "chrome", name: String = "Chrome", packageName: String = "com.android.chrome", needsSetting: Boolean = true) =
        BrowserAutofillStatus(id, name, state, packageName, needsSetting)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun shown(text: String) = compose.onAllNodes(hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun refresh() {
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }

    private fun openPermissions() {
        waitFor("entries")
        compose.onNodeWithTag("settings").performClick()
        waitFor("permissions")
        compose.onNodeWithTag("permissions").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("autofill")
    }

    @Test
    fun theHintAppearsWithTheServiceAndOneDismissHidesItWhileSettingsKeepsTheState() {
        BrowserAutofill.overrideForTests = listOf(status(BrowserAutofillState.Off))
        service.turnOn()
        refresh()
        openPermissions()
        waitFor("browserHint")
        waitFor("browserHintOpen")
        assertTrue("the hint says what Chrome needs for Tessera", shown("Chrome sends websites to Tessera only with"))
        assertTrue("the hint names Chrome's own setting", shown("“Autofill using another service”"))
        compose.onNodeWithTag("browserHintDismiss").performClick()
        waitGone("browserHint")
        waitFor("browserState")
        assertTrue("the state row stays in Settings", shown("Chrome fills passwords itself"))
        compose.waitUntil(5_000) { runBlocking { app.settings.values.first().browserHintDismissed } }
        UiDevice.getInstance(instrumentation).pressBack()
        waitFor("syncNow")
        UiDevice.getInstance(instrumentation).pressBack()
        waitFor("entries")
        compose.onNodeWithTag("settings").performClick()
        waitFor("permissions")
        compose.onNodeWithTag("permissions").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("browserState")
        assertFalse("the dismissed hint stays hidden", compose.exists("browserHint"))
    }

    @Test
    fun whenTheBrowserCannotBeOpenedTheHintGivesShortSteps() {
        BrowserAutofill.overrideForTests = listOf(status(BrowserAutofillState.Unknown, packageName = "no.such.browser"))
        service.turnOn()
        refresh()
        openPermissions()
        waitFor("browserHint")
        waitFor("browserHintSteps")
        assertFalse("no broken button without a settings page", compose.exists("browserHintOpen"))
        assertTrue(shown("open Settings → Autofill services → Autofill using another service."))
    }

    @Test
    fun onboardingShowsTheHintAfterAutofillIsOnAndHidesItOnceTheBrowserIsOn() {
        BrowserAutofill.overrideForTests = listOf(status(BrowserAutofillState.Off))
        service.turnOn()
        refresh()
        waitFor("entries")
        compose.runOnUiThread { app.pendingRoute = "setup" }
        compose.runOnUiThread { app.vault.lock() }
        waitFor("password")
        runBlocking {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
        waitFor("setup")
        waitFor("browserHint")
        BrowserAutofill.overrideForTests = listOf(status(BrowserAutofillState.On))
        refresh()
        waitGone("browserHint")
    }
}
