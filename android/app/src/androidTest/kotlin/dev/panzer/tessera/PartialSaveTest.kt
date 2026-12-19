package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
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
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class PartialSaveTest {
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

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun openEdit(title: String) {
        waitFor("entries")
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:$title"))
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:username")
    }

    private fun makeEntry(title: String, username: String, secret: String): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", title, false),
                FieldValue("username", username, false),
                FieldValue("password", secret, true),
                FieldValue("totp", "otpauth://totp/$title?secret=JBSWY3DPEHPK3PXP", true),
                FieldValue("notes", "keep this note", false),
                FieldValue("custom.Badge", "42", false),
            ),
            null,
        )
    }

    private fun fields(id: String): Map<String, String> = runBlocking { app.vault.item(id) }.fields.associate { it.name to it.value }

    @Test
    fun aLockMidEditKeepsTheDraftAndOnlySavesTheEditedField() {
        val id = makeEntry("Partial lock", "old@example.com", "keep-lock-secret")
        openEdit("Partial lock")
        compose.onNodeWithTag("edit:username").performTextClearance()
        compose.onNodeWithTag("edit:username").performTextInput("typed@example.com")
        compose.runOnUiThread { app.vault.lock() }
        waitFor("password")
        compose.waitUntil(15_000) { app.pendingRoute == "edit/$id" }
        runBlocking {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
        waitFor("edit:username")
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(20_000) { runBlocking { app.vault.item(id) }.fields.any { it.name == "username" && it.value == "typed@example.com" } }
        val saved = fields(id)
        assertEquals("typed@example.com", saved["username"])
        assertEquals("keep-lock-secret", saved["password"])
        assertTrue(saved["totp"]!!.startsWith("otpauth://totp/Partial%20lock?secret=JBSWY3DPEHPK3PXP"))
        assertEquals("keep this note", saved["notes"])
        assertEquals("42", saved["custom.Badge"])
    }

    @Test
    fun aStaleEditorRefusesTheSaveAndKeepsTheOtherChange() {
        val id = makeEntry("Partial stale", "old@example.com", "old-secret")
        openEdit("Partial stale")
        compose.onNodeWithTag("edit:username").performTextClearance()
        compose.onNodeWithTag("edit:username").performTextInput("mine@example.com")
        runBlocking { app.vault.update(id, listOf(FieldValue("password", "other-device-secret", true)), null) }
        compose.onNodeWithTag("save").performClick()
        val conflict = app.getString(R.string.edit_conflict)
        compose.waitUntil(20_000) { compose.onAllNodesWithText(conflict, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        val saved = fields(id)
        assertEquals("other-device-secret", saved["password"])
        assertEquals("old@example.com", saved["username"])
        assertEquals("keep this note", saved["notes"])
        assertTrue("the draft is still open after the conflict", compose.exists("save"))
    }
}
