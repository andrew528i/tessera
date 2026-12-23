package dev.panzer.tessera

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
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
class MoveToNewGroupTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val device = UiDevice.getInstance(instrumentation)
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val shots = "/sdcard/Download/wave-7-w3b"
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
                app.vault.groups.value.filter { it.name == NEW_GROUP }.forEach { app.vault.deleteGroup(it.id) }
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }

        override fun after() {
            runBlocking {
                app.vault.groups.value.filter { it.name == NEW_GROUP }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
                app.settings.setSetupSeen(setupSeen)
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    private companion object {
        const val NEW_GROUP = "Travel plans"
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 20_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun waitForText(text: String, millis: Long = 15_000) =
        compose.waitUntil(millis) { compose.onAllNodes(hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }

    private fun login(title: String): String = runBlocking {
        app.vault.create(Kind.LOGIN, listOf(FieldValue("title", title, false), FieldValue("username", "$title@example.com".lowercase().replace(" ", ""), false)), null)
    }

    private fun groupOf(title: String) = app.vault.entries.value.single { it.title == title }.groupId

    private fun select(vararg titles: String) {
        waitFor("entry:${titles.first()}")
        compose.onNodeWithTag("entry:${titles.first()}").performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("hold:select")
        compose.onNodeWithTag("hold:select").performClick()
        waitFor("selectionBar")
        titles.drop(1).forEach { compose.onNodeWithTag("entry:$it").performClick() }
    }

    @Test
    fun selectedEntriesMoveIntoANewGroupAndUndoBringsThemBack() {
        login("Hotel booking")
        login("Train tickets")
        select("Hotel booking", "Train tickets")
        waitForText("2 selected")
        compose.onNodeWithTag("selectionMove").performClick()
        waitFor("moveTo:new")
        compose.waitForIdle()
        device.executeShellCommand("screencap -p $shots/move-sheet.png")

        compose.onNodeWithTag("moveTo:new").performClick()
        waitFor("groupName")
        compose.onNodeWithTag("groupName").performTextInput(NEW_GROUP)
        compose.waitForIdle()
        device.executeShellCommand("screencap -p $shots/new-group-name.png")
        compose.onNodeWithTag("saveGroup").performClick()

        val message = app.resources.getQuantityString(R.plurals.vault_moved_to_new_group, 2, 2, NEW_GROUP)
        waitForText(message)
        device.executeShellCommand("screencap -p $shots/moved-snackbar.png")
        val group = app.vault.groups.value.single { it.name == NEW_GROUP }.id
        compose.waitUntil(10_000) { groupOf("Hotel booking") == group && groupOf("Train tickets") == group }
        waitGone("selectionBar")

        compose.onNode(hasText(app.getString(R.string.main_undo))).performClick()
        compose.waitUntil(15_000) { groupOf("Hotel booking") == null && groupOf("Train tickets") == null }
        assertTrue("Undo keeps the new group", app.vault.groups.value.any { it.name == NEW_GROUP })
    }

    @Test
    fun cancellingTheNewGroupKeepsTheSelection() {
        login("Hotel booking")
        login("Train tickets")
        select("Hotel booking", "Train tickets")
        waitForText("2 selected")
        compose.onNodeWithTag("selectionMove").performClick()
        waitFor("moveTo:new")
        compose.onNodeWithTag("moveTo:new").performClick()
        waitFor("groupName")
        device.pressBack()
        waitGone("groupName")
        waitFor("selectionBar")
        waitForText("2 selected")
        assertEquals(null, groupOf("Hotel booking"))
        assertTrue(app.vault.groups.value.none { it.name == NEW_GROUP })
    }
}
