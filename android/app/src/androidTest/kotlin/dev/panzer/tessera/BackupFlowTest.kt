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
import androidx.compose.ui.test.performTextClearance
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
import java.time.LocalDate
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class BackupFlowTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val file = "tessera-${LocalDate.now()}.tessera"

    private companion object {
        const val FILES = "com.google.android.documentsui"
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitForText(text: String, millis: Long = 30_000) =
        compose.waitUntil(millis) { compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty() }

    private fun type(tag: String, value: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(value)
    }

    private fun openSettingsRow(tag: String) {
        if (!compose.exists(tag)) {
            compose.onNodeWithTag("settings").performClick()
            waitFor("trashList")
        }
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun pickFile() {
        val listed = device.wait(Until.findObject(By.text(file).pkg(FILES)), 20_000) ?: error("$file is not offered by the file picker")
        listed.click()
        closed()
    }

    private fun closed() {
        assertTrue("the file picker did not hand the app back", device.wait(Until.gone(By.pkg(FILES)), 20_000))
    }

    @Before
    @After
    fun forgetBackups() {
        device.executeShellCommand("content delete --uri content://media/external/downloads --where glob('tessera-*.tessera',_display_name)")
        device.executeShellCommand("find /sdcard/Download -name tessera-*.tessera -delete")
    }

    @Test
    fun aLonePhoneIsBackedUpResetAndBroughtBackFromTheFile() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) app.reset(password!!)
            app.vault.createVault(password!!, "Backup phone")
            app.settings.setSetupSeen(SETUP_VERSION)
            val group = app.vault.createGroup("Saved")
            app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Backup login", false), FieldValue("password", "kept-in-backup", true)), group)
            val note = app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Backup note", false)), null)
            app.vault.attach(note, "codes.txt", "4f2a-91bc".toByteArray())
            app.vault.enter()
        }
        waitFor("entry:Backup login")

        openSettingsRow("resetPhone")
        waitFor("resetAlone")
        compose.onNodeWithTag("resetExport").performClick()
        waitFor("exportPassword")
        type("exportPassword", "not the password")
        compose.onNodeWithTag("exportConfirm").performClick()
        waitFor("exportError")
        type("exportPassword", password!!)
        compose.onNodeWithTag("exportConfirm").performClick()
        val name = device.wait(Until.findObject(By.res("android", "title").pkg(FILES)), 60_000) ?: error("the save dialog did not open")
        assertEquals("the backup is named after today", file, name.text)
        device.findObject(By.res("android", "button1").pkg(FILES)).click()
        closed()
        waitForText("Backup saved")
        compose.waitUntil(15_000) { compose.onAllNodes(hasText("Backup saved", substring = true)).fetchSemanticsNodes().isEmpty() }
        val listed = device.executeShellCommand("ls /sdcard/Download")
        assertTrue("the backup is written, Downloads holds: $listed", listed.lines().any { it.trim() == file })

        openSettingsRow("resetPhone")
        waitFor("resetPassword")
        type("resetPassword", "not the password")
        compose.onNodeWithTag("resetConfirm").performClick()
        waitFor("resetError")
        assertEquals(Stage.Unlocked, app.vault.stage.value)
        type("resetPassword", password)
        compose.onNodeWithTag("resetConfirm").performClick()
        waitFor("createVault")
        assertEquals(Stage.Unpaired, app.vault.stage.value)
        assertTrue("nothing of the old vault is left", app.vault.entries.value.isEmpty() && app.generated.items.value.isEmpty())

        compose.onNodeWithTag("restoreVault").performClick()
        waitFor("chooseBackup")
        compose.onNodeWithTag("chooseBackup").performClick()
        pickFile()
        waitFor("pickedBackup")
        type("backupPassword", "not the password")
        compose.onNodeWithTag("restore").performClick()
        waitFor("restoreError")
        assertEquals(Stage.Unpaired, app.vault.stage.value)
        type("backupPassword", password)
        type("deviceName", "Restored phone")
        compose.onNodeWithTag("restore").performClick()
        waitFor("setup")
        compose.onNodeWithTag("setupDone").performScrollTo().performClick()
        waitFor("entry:Backup login")
        waitFor("entry:Backup note")
        val restored = app.vault.entries.value
        val note = restored.single { it.title == "Backup note" }
        val attachment = runBlocking { app.vault.item(note.id) }.attachments.single()
        assertEquals("4f2a-91bc", String(runBlocking { app.vault.attachment(note.id, attachment) }))
        assertEquals("Saved", restored.single { it.title == "Backup login" }.groupName)
        val devices = runBlocking { app.vault.devices() }
        assertEquals("the restored vault starts with this phone alone", listOf("Restored phone"), devices.map { it.name })

        openSettingsRow("importBackup")
        pickFile()
        waitFor("importPassword")
        type("importPassword", password)
        compose.onNodeWithTag("importConfirm").performClick()
        waitForText("already here")
        assertEquals("importing the same backup again adds nothing", restored.map { it.title }.sorted(), app.vault.entries.value.map { it.title }.sorted())
    }
}
