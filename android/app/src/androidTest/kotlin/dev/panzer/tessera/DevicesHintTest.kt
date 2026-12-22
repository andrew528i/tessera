package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.Tessera

@RunWith(AndroidJUnit4::class)
class DevicesHintTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()

    private var setupSeen = 0
    private var removedNotice = false

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                removedNotice = app.settings.values.first().deviceRemoved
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
            runBlocking {
                app.settings.setSetupSeen(setupSeen)
                app.settings.setDeviceRemoved(removedNotice)
            }
        }
    }

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitForText(text: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) {
                compose.onAllNodes(hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$text\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    @Test
    fun removingADeviceWarnsAboutItsCopyAndOffersThePasswordChange() {
        val invite = runBlocking { app.vault.invite(Addresses.wifi(app) ?: "127.0.0.1", "Old phone") }
        val directory = File(instrumentation.targetContext.cacheDir, "old-phone").apply { deleteRecursively() }
        val old = Tessera(directory.path)
        try {
            runBlocking {
                val phone = old.inviteHost(invite.link)
                old.pair(invite.link, "Old phone", Addresses.resolve(phone.address)!!)
                app.vault.syncNow()
            }

            waitFor("entries")
            compose.onNodeWithTag("settings").performClick()
            waitFor("devices")
            compose.onNodeWithTag("devices").performScrollTo().performClick()
            waitFor("device:Old phone")
            compose.onNodeWithTag("device:Old phone").performClick()
            waitFor("removeDevice")
            compose.onNodeWithTag("removeDevice").performClick()
            waitFor("confirmRemoveDevice")
            compose.onNodeWithTag("confirmRemoveDevice").performClick()

            val hint = compose.activity.getString(R.string.devices_removed_keep, "Old phone")
            waitForText(hint)
            assertTrue("the device is gone from the vault", runBlocking { app.vault.devices().none { it.name == "Old phone" } })
            val action = compose.activity.getString(R.string.settings_change_password)
            waitForText(action)
            waitFor("removedDeviceNote")
            assertTrue("the note stays on the Devices screen", compose.exists("removedDeviceNote"))
            compose.onNodeWithTag("changePasswordFromDevices").performClick()
            waitFor("currentPassword")
            compose.onNodeWithTag("currentPassword", useUnmergedTree = true).assertIsDisplayed()
            val cancel = compose.activity.getString(R.string.settings_cancel)
            compose.onNode(hasText(cancel), useUnmergedTree = true).performClick()
            compose.waitUntil(15_000) { !compose.exists("currentPassword") }
            compose.onNodeWithTag("groups").performScrollTo().performClick()
            compose.waitUntil(15_000) { !compose.exists("groups") }
            compose.onNodeWithTag("back").performClick()
            waitFor("groups")
            assertFalse("the dialog does not reopen after visiting another screen", compose.exists("currentPassword"))
            compose.onNodeWithTag("back").performClick()
            waitFor("settings")
            compose.onNodeWithTag("settings").performClick()
            waitFor("devices")
            compose.onNodeWithTag("devices").performScrollTo().performClick()
            waitFor("removedDeviceNote")
            compose.onNodeWithTag("dismissRemovedDevice").performClick()
            compose.waitUntil(15_000) { !compose.exists("removedDeviceNote") }
            assertFalse("dismissing clears the note for good", runBlocking { app.settings.values.first().deviceRemoved })
        } finally {
            directory.deleteRecursively()
            runBlocking {
                runCatching { old.lock() }
                runCatching {
                    if (app.vault.stage.value == Stage.Unlocked && app.vault.devices().any { it.name == "Old phone" }) {
                        app.vault.removeDevice(old.fingerprint())
                    }
                }
            }
        }
    }
}
