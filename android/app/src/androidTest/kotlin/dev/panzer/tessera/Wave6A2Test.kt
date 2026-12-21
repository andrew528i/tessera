package dev.panzer.tessera

import android.content.ClipboardManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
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
class Wave6A2Test {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val device = UiDevice.getInstance(instrumentation)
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
            runBlocking {
                app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
                app.vault.groups.value.filter { it.name.startsWith("A2 ") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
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
                app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
                app.vault.groups.value.filter { it.name.startsWith("A2 ") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            val shown = runCatching { compose.onAllNodes(androidx.compose.ui.test.isRoot(), useUnmergedTree = true).printToString(Int.MAX_VALUE) }.getOrElse { it.message ?: "no tree" }
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n$shown", timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun bound(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot

    private fun scrollClick(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun backUntilGone(tag: String) {
        repeat(3) {
            if (!compose.exists(tag)) return
            device.pressBack()
            Thread.sleep(300)
        }
        waitGone(tag)
    }

    private fun copied(): String? {
        var text: String? = null
        instrumentation.runOnMainSync {
            text = compose.activity.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
        }
        return text
    }

    @Test
    fun theWifiShareSheetCentresALargeCodeAndClosesWithABackButton() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "A2 Cafe Wi-Fi", false),
                    FieldValue("username", "Cafe Lumen", false),
                    FieldValue("password", "lumen-pass-2026", true),
                    FieldValue("urls", "androidapp://com.android.settings", false),
                ),
                null,
            )
        }
        waitFor("entry:A2 Cafe Wi-Fi")
        compose.onNodeWithTag("entry:A2 Cafe Wi-Fi").performClick()
        waitFor("shareNetwork")
        compose.onNodeWithTag("shareNetwork").performClick()
        waitFor("networkCode")
        assertEquals("the network name is above the code", "Cafe Lumen", text("networkName"))
        val density = app.resources.displayMetrics.density
        val code = bound("networkCode")
        assertTrue("the QR is large: ${code.width / density}dp", code.width >= 240f * density)
        val cs = bound("closeNetworkShare")
        assertTrue("the network name sits above the code", bound("networkName").bottom <= code.top)
        assertTrue("the close button is in the sheet header: ${cs.top}", cs.top < code.top)
        compose.onNodeWithTag("closeNetworkShare").performClick()
        waitGone("networkCode")
    }

    @Test
    fun recentGeneratedPasswordsAreOneStepFromTheEditorAndTheGenerator() {
        runBlocking {
            app.vault.keepGenerated("Recent-Pass-1", "github.com", null, "alex.morgan")
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "A2 GitHub", false),
                    FieldValue("username", "alex.morgan", false),
                    FieldValue("password", "old-pass-0", true),
                    FieldValue("urls", "https://github.com", false),
                ),
                null,
            )
        }
        waitFor("entry:A2 GitHub")
        compose.onNodeWithTag("entry:A2 GitHub").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("generate").performClick()
        waitFor("generated")
        waitFor("recent:Github")
        compose.onNodeWithTag("recentUse:Github").performClick()
        waitGone("generated")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        val saved = app.vault.entries.value.first { it.title == "A2 GitHub" }
        val savedPassword = runBlocking { app.vault.item(saved.id) }.fields.first { it.name == "password" }.value
        assertEquals("the recent password filled the field", "Recent-Pass-1", savedPassword)

        runBlocking { app.vault.keepGenerated("Recent-Pass-2", "github.com", null, "alex.morgan") }
        compose.onNodeWithTag("back").performClick()
        waitFor("entries")
        compose.onNodeWithTag("settings").performClick()
        waitFor("syncNow")
        scrollClick("generator")
        waitFor("generatorSample")
        compose.onNodeWithTag("recent:Github").performScrollTo()
        waitFor("recent:Github")
        compose.onNodeWithTag("recentCopy:Github").performClick()
        compose.waitUntil(5_000) { copied() == "Recent-Pass-2" }
        compose.onNodeWithTag("back").performClick()
    }

    @Test
    fun aDisabledButtonSaysWhyOnUnlockGroupAndFieldDialogs() {
        runBlocking {
            app.vault.createGroup("A2 Work")
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "A2 GitHub", false),
                    FieldValue("username", "alex.morgan", false),
                    FieldValue("password", "old-pass-0", true),
                ),
                null,
            )
        }
        waitFor("entry:A2 GitHub")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        scrollClick("addField")
        waitFor("fieldName")
        assertEquals("the new field dialog says what is missing", app.getString(R.string.reason_field_name), text("fieldNameReason"))
        compose.onNodeWithTag("fieldName").performTextInput("Card PIN")
        waitGone("fieldNameReason")
        backUntilGone("fieldName")
        compose.onNodeWithTag("cancel").performClick()
        waitFor("entries")

        compose.onNodeWithTag("settings").performClick()
        waitFor("syncNow")
        scrollClick("groups")
        waitFor("groupRow:A2 Work")
        compose.onNodeWithTag("newGroup").performClick()
        waitFor("groupName")
        assertEquals("the new group dialog says what is missing", app.getString(R.string.reason_group_name), text("groupNameReason"))
        compose.onNodeWithTag("groupName").performTextInput("Family")
        waitGone("groupNameReason")
        backUntilGone("groupName")
        compose.onNodeWithTag("renameGroup:A2 Work").performClick()
        waitFor("groupName")
        assertEquals("the rename sheet says the name did not change", app.getString(R.string.reason_group_unchanged), text("groupNameReason"))
        compose.onNodeWithTag("groupName").performTextClearance()
        waitFor("groupNameReason")
        assertEquals("the rename sheet says a name is needed", app.getString(R.string.reason_group_name), text("groupNameReason"))
        backUntilGone("groupName")
        device.pressBack()
        waitFor("syncNow")
        device.pressBack()
        waitFor("entries")

        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        assertEquals("the unlock button says what is missing", app.getString(R.string.reason_master_password), text("unlockReason"))
        compose.onNodeWithTag("password").performTextInput(password!!)
        waitGone("unlockReason")
        compose.onNodeWithTag("unlock").performClick()
        waitFor("entries")
    }

    @Test
    fun theChooseEntriesButtonAndExportDialogSayWhyTheyAreOff() {
        val work = runBlocking { app.vault.createGroup("A2 Work") }
        runBlocking {
            app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "A2 GitHub", false), FieldValue("password", "old-pass-0", true)), work)
        }
        waitFor("group:A2 Work")
        compose.onNodeWithTag("group:A2 Work").performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("groupMenu:choose")
        compose.onNodeWithTag("groupMenu:choose").performClick()
        waitFor("chooseEntries")
        assertEquals("choosing entries says what is missing", app.getString(R.string.reason_choose_entries), text("chooseReason"))
        compose.onNodeWithTag("chooseEntry:A2 GitHub").performClick()
        waitGone("chooseReason")
        compose.onNodeWithTag("back").performClick()
        waitFor("entries")

        compose.onNodeWithTag("settings").performClick()
        waitFor("syncNow")
        scrollClick("exportBackup")
        waitFor("exportPassword")
        assertEquals("the export dialog says what is missing", app.getString(R.string.reason_master_password), text("exportReason"))
        compose.onNodeWithTag("exportPassword").performTextInput(password!!)
        waitGone("exportReason")
        backUntilGone("exportPassword")
        compose.onNodeWithTag("back").performClick()
    }
}
