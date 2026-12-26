package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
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

@RunWith(AndroidJUnit4::class)
class LockedSaveUnlockTest {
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
        }

        override fun after() {
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun shot(name: String) {
        device.executeShellCommand("screencap -p /data/local/tmp/$name")
    }

    @Test
    fun theNextUnlockAppliesTheSavedLoginAndShowsOneQuietMessage() {
        val username = "unlock-${System.currentTimeMillis()}@example.com"
        val title = "Locked shop"
        runBlocking {
            app.locked.clear()
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.lock()
            app.vault.saveLocked("locked.example", null, title, username, "locked-pass-1", "https://locked.example", null)
        }
        assertEquals("the vault stays locked after the locked save", Stage.Locked, app.vault.stage.value)
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("password").performImeAction()

        val message = app.getString(R.string.autofill_saved_title) + " · " + app.getString(R.string.autofill_outcome_pair, title, username)
        try {
            compose.waitUntil(20_000) { compose.onAllNodes(hasText(message), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the quiet message did not appear\n" + compose.onRoot().printToString(), timeout)
        }
        shot("inbox-message-after-unlock.png")
        val entry = app.vault.entries.value.firstOrNull { it.username == username }
            ?: error("the saved login did not appear after unlock: " + app.vault.entries.value.map { it.username })
        assertEquals(title, entry.title)
        assertTrue("the locked copy is gone once applied", app.locked.load().isEmpty())
        val activity = runBlocking { app.vault.activity() }.firstOrNull { it.action == "inbox" }
            ?: error("the applied login left no activity record")
        assertEquals(listOf(entry.id), activity.entries)
        assertTrue(activity.device.isNotEmpty())

        compose.onAllNodes(hasText(app.getString(R.string.journal_title)) and hasClickAction())[0].performClick()
        waitFor("undo:${activity.id}")
        device.wait(Until.findObject(By.text(app.getString(R.string.activity_action_inbox))), 10_000)
            ?: error("the activity screen does not name the locked save, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
        shot("inbox-activity.png")

        compose.onNodeWithTag("undo:${activity.id}").performClick()
        waitFor("undoConfirm")
        compose.onNodeWithTag("undoConfirm").performClick()
        compose.waitUntil(15_000) { compose.onAllNodesWithText(app.getString(R.string.activity_undone), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        val trashed = runBlocking { app.vault.trashed() }
        assertTrue("undo moves the login to the trash", trashed.any { it.username == username })
    }

    @Test
    fun aLockedUpdateSaysThePasswordChangedAndKeepsTheOldOneInHistory() {
        val username = "locked-update-${System.currentTimeMillis()}@example.com"
        val title = "Locked mail"
        val existing = runBlocking {
            app.locked.clear()
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            val id = app.vault.create(
                uniffi.tessera.Kind.LOGIN,
                listOf(
                    uniffi.tessera.FieldValue("title", title, false),
                    uniffi.tessera.FieldValue("username", username, false),
                    uniffi.tessera.FieldValue("password", "old-locked-pass", true),
                    uniffi.tessera.FieldValue("urls", "androiddev://locked", false),
                ),
                null,
            )
            app.vault.lock()
            app.vault.saveLocked("locked-update.example", null, title, username, "new-locked-pass", "https://locked-update.example", null, update = id)
            id
        }
        assertEquals("the vault stays locked after the locked save", Stage.Locked, app.vault.stage.value)
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("password").performImeAction()

        val message = app.getString(R.string.autofill_updated_title) + " · " + app.getString(R.string.autofill_outcome_pair, title, username) + " · " + app.getString(R.string.autofill_history_hint)
        try {
            compose.waitUntil(20_000) { compose.onAllNodes(hasText(message), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the update message did not appear\n" + compose.onRoot().printToString(), timeout)
        }
        val fields = runBlocking { app.vault.item(existing) }.fields.associate { it.name to it.value }
        assertEquals("the password is updated in place", "new-locked-pass", fields["password"])
        assertEquals("no duplicate login is created", 1, app.vault.entries.value.count { it.username == username })
        val history = runBlocking { app.vault.history(existing) }
        assertTrue("the old password is in the history", history.any { version -> version.fields.any { it.name == "password" && it.value == "old-locked-pass" } })
    }
}