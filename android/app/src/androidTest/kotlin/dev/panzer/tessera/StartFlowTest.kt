package dev.panzer.tessera

import android.os.Build
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Target
import uniffi.tessera.Tessera

@RunWith(AndroidJUnit4::class)
class StartFlowTest {
    private val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(compose)

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val app = context.applicationContext as TesseraApplication

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun text(tag: String): String =
        compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun assertFocused(tag: String) = compose.waitUntil(5_000) { runCatching { compose.onNodeWithTag(tag).assertIsFocused() }.isSuccess }

    @Test
    fun aFreshPhoneStartsItsOwnVaultAndBringsInAnotherDevice() {
        assumeTrue("needs a freshly installed app, run make check", InstrumentationRegistry.getArguments().getString("fresh") != null)
        assertEquals(Stage.Unpaired, app.vault.stage.value)
        runBlocking { app.settings.setSetupSeen(0) }
        val password = "correct horse battery"

        waitFor("createVault")
        compose.onNodeWithTag("joinVault").performClick()
        waitFor("joinUseLink")
        compose.onNodeWithTag("joinUseLink").performClick()
        waitFor("link")
        assertTrue("an untouched pair screen shows no reason", !compose.exists("pairReason"))
        compose.onNodeWithTag("link").performTextInput("x")
        compose.onNodeWithTag("link").performTextClearance()
        waitFor("pairReason")
        assertEquals("the pair button says what is missing", app.getString(R.string.reason_pair_link), text("pairReason"))
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("scan")
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("createVault")
        compose.onNodeWithTag("createVault").performClick()

        waitFor("newPassword")
        assertFocused("newPassword")
        compose.onNodeWithTag("create").performScrollTo().assertIsEnabled().performClick()
        waitFor("newPassword:problem")
        waitFor("repeatPassword:problem")
        assertFocused("newPassword")
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("createVault")
        compose.onNodeWithTag("createVault").performClick()

        waitFor("strength")
        assertEquals(app.getString(R.string.reason_at_least_8), text("strength"))
        compose.onNodeWithTag("newPassword").performTextInput("password1")
        compose.waitUntil(5_000) { text("strength") == app.getString(R.string.strength_weak) }
        compose.onNodeWithTag("newPassword").performTextClearance()
        compose.onNodeWithTag("newPassword").performTextInput(password)
        compose.waitUntil(5_000) { text("strength") == app.getString(R.string.strength_strong) }
        compose.onNodeWithTag("newPassword").performImeAction()
        assertFocused("repeatPassword")
        compose.onNodeWithTag("repeatPassword").performTextInput("something else")
        compose.waitForIdle()
        assertTrue("no complaint while the repeat is still being typed", !compose.exists("repeatPassword:problem"))
        compose.onNodeWithTag("newPassword").performClick()
        waitFor("repeatPassword:problem")
        assertEquals(app.getString(R.string.create_mismatch), text("repeatPassword:problem"))
        compose.onNodeWithTag("create").performScrollTo().performClick()
        assertFocused("repeatPassword")
        compose.onNodeWithTag("repeatPassword").performTextClearance()
        compose.onNodeWithTag("repeatPassword").performTextInput(password)
        compose.waitUntil(5_000) { !compose.exists("repeatPassword:problem") }
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("createVault")
        compose.onNodeWithTag("createVault").performClick()
        waitFor("create")
        compose.activityRule.scenario.recreate()
        waitFor("create")
        compose.onNodeWithTag("create").performScrollTo().performClick()

        waitFor("nextStep:Autofill")
        assertEquals(Stage.Unlocked, app.vault.stage.value)
        waitFor("nextStep:Import")
        compose.onNodeWithTag("nextStep:Device").performScrollTo().performClick()
        waitFor("guestScan")
        compose.onNodeWithTag("back").performClick()
        waitFor("nextStepClose:Device")
        compose.onNodeWithTag("nextStepClose:Device").performScrollTo().performClick()
        compose.waitUntil(10_000) { !compose.exists("nextStep:Device") }
        assertTrue("only the closed step goes away", compose.exists("nextStep:Autofill") && compose.exists("nextStep:Import"))
        compose.activityRule.scenario.recreate()
        waitFor("nextStep:Autofill")
        assertTrue("a closed step is remembered", !compose.exists("nextStep:Device"))
        compose.onNodeWithTag("settings").performClick()
        waitFor("showSteps")
        compose.onNodeWithTag("showSteps").performScrollTo().performClick()
        waitFor("nextStep:Device")
        compose.onNodeWithTag("nextStepsHide").performClick()
        compose.waitUntil(10_000) { !compose.exists("nextSteps") }
        waitFor("emptyVault")
        compose.onNodeWithTag("addFirstLogin").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("cancel").performClick()
        waitFor("emptyVault")
        val mine = runBlocking { app.vault.devices() }.single()
        assertTrue("this phone is the only device: $mine", mine.`this` && mine.name == Build.MODEL && !mine.desktop)

        runBlocking { app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Made on the phone", false), FieldValue("password", "phone-only", true)), null) }
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entry:Made on the phone")

        val host = Addresses.wifi(context) ?: "127.0.0.1"
        val invite = runBlocking { app.vault.invite(host, "Laptop") }
        val directory = File(context.cacheDir, "start-laptop").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        try {
            val inviter = laptop.inviteHost(invite.link)
            assertEquals(mine.fingerprint, inviter.fingerprint)
            val target = Target(inviter.fingerprint, "phone", runBlocking { Addresses.resolve(inviter.address) }!!)
            laptop.pair(invite.link, "Laptop", target.address)
            laptop.unlock(password)
            assertTrue("the new device gets the vault from the phone", laptop.entries().any { it.title == "Made on the phone" })
            assertEquals(setOf(Build.MODEL, "Laptop"), laptop.peers().map { it.name }.toSet())
        } finally {
            laptop.lock()
            directory.deleteRecursively()
        }
    }
}
