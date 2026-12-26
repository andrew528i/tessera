package dev.panzer.tessera

import android.content.Intent
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.SampleActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class EntryChecksTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val device = UiDevice.getInstance(instrumentation)
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val shots = "/sdcard/Download/wave-7-w3"
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            device.executeShellCommand("mkdir -p $shots")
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

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { !compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not go away, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun typed(tag: String) = compose.onNodeWithTag(tag).fetchSemanticsNode().config[SemanticsProperties.EditableText].text

    private fun tapSave() {
        compose.onNodeWithTag("save").performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        device.executeShellCommand("screencap -p $shots/$name.png")
    }

    private fun newEntry(kind: String) {
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:$kind")
        compose.onNodeWithTag("kind:$kind").performClick()
        waitFor("edit:title")
    }

    private fun fields(title: String): Map<String, String?> {
        compose.waitUntil(5_000) { app.vault.entries.value.any { it.title == title } }
        val entry = app.vault.entries.value.single { it.title == title }
        return runBlocking { app.vault.item(entry.id) }.fields.associate { it.name to it.value }
    }

    @Test
    fun saveOnAnEmptyNewEntryIsDisabledAndSaysWhy() {
        newEntry("Login")
        compose.onNodeWithTag("save").assertIsNotEnabled()
        assertEquals(app.getString(R.string.edit_save_needs_something), text("saveReason"))
        shot("empty-new-entry")
        compose.onNodeWithTag("edit:username").performTextInput("someone@example.com")
        compose.onNodeWithTag("save").assertIsEnabled()
        waitGone("saveReason")
        tapSave()
        waitGone("save")
        assertEquals("someone@example.com", fields("someone@example.com")["username"])
    }

    @Test
    fun aCardKeepsWhatWasTypedWarnsAndSavesOnlyWhenAskedTo() {
        newEntry("Card")
        compose.onNodeWithTag("edit:title").performTextInput("Odd card")
        compose.onNodeWithTag("edit:card.number").performTextInput("abcd 1234")
        compose.onNodeWithTag("edit:card.expiry").performTextInput("13/99")
        compose.onNodeWithTag("edit:title").performClick()
        waitFor("edit:card.number:problem")
        assertEquals(app.getString(R.string.problem_card_characters), text("edit:card.number:problem"))
        assertEquals(app.getString(R.string.problem_expiry), text("edit:card.expiry:problem"))
        shot("card-problems")
        tapSave()
        waitFor("fixProblems")
        val named = app.getString(R.string.edit_problems_text, app.getString(R.string.field_card_number) + " · " + app.getString(R.string.field_card_expiry))
        assertEquals("the dialog names the fields", named, text("problemsText"))
        shot("card-save-anyway")
        compose.onNodeWithTag("fixProblems").performClick()
        waitGone("fixProblems")
        compose.onNodeWithTag("save").assertIsDisplayed()
        tapSave()
        waitFor("saveAnyway")
        compose.onNodeWithTag("saveAnyway").performClick()
        waitGone("save")
        val saved = fields("Odd card")
        assertEquals("letters are never dropped", "abcd 1234", saved["card.number"])
        assertEquals("1399", saved["card.expiry"])
    }

    @Test
    fun billingFieldsShowOnceAndNeverRaiseAQuestion() {
        newEntry("Card")
        compose.onNodeWithTag("edit:title").performTextInput("Billing card")
        compose.onNodeWithTag("edit:card.number").performTextInput("4111111111111111")
        compose.onNodeWithTag("billingToggle").performScrollTo().performClick()
        waitFor("edit:card.billing.postal")
        assertEquals(1, compose.onAllNodes(hasTestTag("edit:card.billing.postal"), useUnmergedTree = true).fetchSemanticsNodes().size)
        compose.onNodeWithTag("edit:card.billing.postal").performScrollTo().performTextInput("x")
        compose.onNodeWithTag("edit:card.billing.email").performScrollTo().performTextInput("not an email")
        assertFalse(compose.exists("edit:card.billing.postal:problem") || compose.exists("edit:card.billing.email:problem"))
        tapSave()
        waitGone("save")
        assertFalse("optional billing fields never ask", compose.exists("fixProblems"))
        assertEquals("x", fields("Billing card")["card.billing.postal"])
    }

    @Test
    fun aCardNumberShowsItsTypeAndGroupsOfFour() {
        newEntry("Card")
        compose.onNodeWithTag("edit:title").performTextInput("Visa card")
        compose.onNodeWithTag("edit:card.number").performTextInput("4111111111111111")
        waitFor("cardType")
        assertEquals("VISA", text("cardType"))
        assertEquals("grouped by four while typing", "•••• •••• •••• ••••", typed("edit:card.number"))
        compose.onNodeWithTag("edit:card.expiry").performTextInput("0829")
        assertFalse(compose.exists("edit:card.number:problem"))
        shot("card-type")
        tapSave()
        waitGone("save")
        assertEquals("4111111111111111", fields("Visa card")["card.number"])
    }

    @Test
    fun aWebsiteThatIsNotAnAddressIsWarnedButKept() {
        newEntry("Login")
        compose.onNodeWithTag("edit:title").performTextInput("My bank")
        compose.onNodeWithTag("edit:urls:0").performTextInput("mybank")
        compose.onNodeWithTag("edit:title").performClick()
        waitFor("edit:urls:0:problem")
        assertEquals(app.getString(R.string.problem_website_domain), text("edit:urls:0:problem"))
        shot("website-problem")
        tapSave()
        waitFor("saveAnyway")
        compose.onNodeWithTag("saveAnyway").performClick()
        waitGone("save")
        assertEquals("https://mybank", fields("My bank")["urls"])
    }

    @Test
    fun aWrong2faKeyIsExplainedOnceUnderTheField() {
        newEntry("Login")
        compose.onNodeWithTag("edit:title").performTextInput("Two factor")
        compose.onNodeWithTag("edit:totp").performScrollTo().performTextInput("hello world")
        tapSave()
        waitFor("edit:totp:problem")
        val message = app.getString(R.string.core_totp_not_a_key)
        assertEquals(message, text("edit:totp:problem"))
        assertFalse("base32 is a technical word", message.contains("base32", ignoreCase = true))
        assertEquals("one message, not two", 1, compose.onAllNodes(hasTestTag("edit:totp:problem"), useUnmergedTree = true).fetchSemanticsNodes().size)
        shot("totp-problem")
        assertFalse("nothing is saved with a wrong key", app.vault.entries.value.any { it.title == "Two factor" })
        compose.onNodeWithTag("cancel").performClick()
        waitFor("discard")
        compose.onNodeWithTag("discard").performClick()
        waitGone("discard")
    }

    @Test
    fun anOldCardIsNotQuestionedWhenOnlyItsNotesChange() {
        runBlocking {
            app.vault.create(
                Kind.CARD,
                listOf(FieldValue("title", "Old card", false), FieldValue("card.number", "12345", true), FieldValue("urls", "intranet", false)),
                null,
            )
        }
        waitFor("entry:Old card")
        compose.onNodeWithTag("entry:Old card").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("edit:notes").performScrollTo().performTextInput("kept in the drawer")
        tapSave()
        waitGone("save")
        assertFalse("no question for values saved before", compose.exists("fixProblems"))
        assertEquals("kept in the drawer", fields("Old card")["notes"])
    }

    @Test
    fun typingTheSampleByHandIsNotCountedAsAutofill() {
        app.startActivity(Intent(app, SampleActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        val fields = device.wait(Until.findObjects(By.clazz("android.widget.EditText")), 15_000) ?: error("the sample page did not open")
        fields[0].text = SampleActivity.EMAIL
        fields[1].text = SampleActivity.PASSWORD
        compose.waitUntil(15_000) { device.hasObject(By.text(app.getString(R.string.sample_waiting))) }
        assertFalse(device.hasObject(By.text(app.getString(R.string.sample_filled))))
        device.findObject(By.text(app.getString(R.string.sample_done))).click()
    }

    @Test
    fun theSampleSignInIsFilledByTessera() {
        val target = instrumentation.context.packageName
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        val keyboard = device.executeShellCommand("settings get secure default_input_method").trim()
        val provider = device.executeShellCommand("settings get secure autofill_service").trim().takeIf { it.isNotEmpty() && it != "null" }
        device.executeShellCommand("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        device.executeShellCommand("ime enable $plain")
        device.executeShellCommand("ime set $plain")
        try {
            app.startActivity(Intent(app, SampleActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            device.wait(Until.findObjects(By.clazz("android.widget.EditText")), 15_000)?.firstOrNull()?.click() ?: error("the sample page did not open")
            val suggestion = Until.findObject(By.text(app.getString(R.string.sample_login)))
            device.wait(suggestion, 15_000) ?: error("Tessera offered nothing")
            device.executeShellCommand("screencap -p $shots/sample-offer.png")
            device.waitForIdle()
            device.wait(suggestion, 5_000)?.click() ?: error("the offer went away")
            compose.waitUntil(15_000) { device.hasObject(By.text(app.getString(R.string.sample_filled))) }
            device.executeShellCommand("screencap -p $shots/sample-filled.png")
            device.findObject(By.text(app.getString(R.string.sample_done))).click()
        } finally {
            device.executeShellCommand(provider?.let { "settings put secure autofill_service $it" } ?: "settings delete secure autofill_service")
            if (keyboard.isNotEmpty()) device.executeShellCommand("ime set $keyboard")
            device.executeShellCommand("ime disable $plain")
        }
    }
}
