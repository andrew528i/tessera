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
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.screens.ScannedCodes
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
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
class TotpScanTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val shots = "/sdcard/Download/wave-8-w10d-scan"
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            device.executeShellCommand("pm grant ${app.packageName} android.permission.CAMERA")
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
                app.vault.entries.value.filter { it.title == ISSUER }.forEach { runCatching { app.vault.purge(it.id) } }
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

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun shot(name: String) {
        Thread.sleep(500)
        device.executeShellCommand("mkdir -p $shots")
        device.executeShellCommand("screencap -p $shots/$name.png")
    }

    private fun scan(name: String) {
        ScannedCodes.show(URI)
        compose.onNodeWithTag("scanTotp").performScrollTo().performClick()
        try {
            compose.waitUntil(10_000) { compose.exists("totpCode") }
        } catch (_: ComposeTimeoutException) {
        }
        shot(name)
    }

    @Test
    fun aCodeReadIntoANewLoginWithoutANameWaitsForTheRest() {
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        val before = app.vault.entries.value.size
        ScannedCodes.show(NAMELESS)
        compose.onNodeWithTag("scanTotp").performScrollTo().performClick()
        message(app.getString(R.string.edit_totp_waiting))
        shot("new-login-nameless")
        assertTrue("the editor stays open", compose.exists("edit:title"))
        assertEquals("nothing is saved yet", before, app.vault.entries.value.size)
        compose.onNodeWithTag("cancel").performClick()
        waitFor("discard")
        compose.onNodeWithTag("discard").performClick()
        waitFor("entries")
    }

    private fun message(text: String) {
        try {
            compose.waitUntil(10_000) { compose.onAllNodes(hasText(text), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$text\" was not shown, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    @Test
    fun aCodeReadIntoANewLoginSavesItAndOpensTheDetails() {
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        scan("new-login")
        waitFor("totpCode")
        message(app.getString(R.string.edit_totp_saved_new))
        val saved = app.vault.entries.value.single { it.title == ISSUER }
        val fields = runBlocking { app.vault.item(saved.id) }.fields.associate { it.name to it.value }
        assertEquals("the account name becomes the login", ACCOUNT, fields["username"])
        assertTrue("the scanned 2FA key is saved", fields["totp"].orEmpty().contains("secret=$SECRET"))
    }

    @Test
    fun aCodeReadIntoAnEditedLoginSavesTheOtherChangesToo() {
        val id = runBlocking {
            app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Scan target", false), FieldValue("username", "anna", false), FieldValue("password", "violet-harbor-27", true)), null)
        }
        waitFor("entry:Scan target")
        compose.onNodeWithTag("entry:Scan target").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:username")
        compose.onNodeWithTag("edit:username").performTextInput(".schmidt")
        scan("edited-login")
        waitFor("totpCode")
        message(app.getString(R.string.edit_totp_saved_with_changes))
        val fields = runBlocking { app.vault.item(id) }.fields.associate { it.name to it.value }
        assertEquals("the unsaved login change goes into the same save", "anna.schmidt", fields["username"])
        assertEquals("Scan target", app.vault.entries.value.single { it.id == id }.title)
        assertTrue("the scanned 2FA key is saved", fields["totp"].orEmpty().contains("secret=$SECRET"))
    }

    private companion object {
        const val ISSUER = "Steam"
        const val ACCOUNT = "alexmorgan_42"
        const val SECRET = "KRSXG5DSMRVXIZLT"
        const val URI = "otpauth://totp/Steam:alexmorgan_42?secret=$SECRET&issuer=Steam"
        const val NAMELESS = "otpauth://totp/?secret=GEZDGNBVGY3TQOJQ"
    }
}
