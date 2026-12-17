package dev.panzer.tessera

import android.content.ContentValues
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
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
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class OnboardingImportTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val testContext = InstrumentationRegistry.getInstrumentation().context

    private companion object {
        const val FILES = "com.google.android.documentsui"
        const val PASSWORD = "correct horse battery"
        val DOWNLOADS = listOf("onboarding-backup.tessera", "onboarding-keepass.xml", "onboarding-1password.1pux", "onboarding-bitwarden.json")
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

    private fun type(tag: String, value: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(value)
    }

    private fun clickWhenStable(by: BySelector, timeout: Long = 15_000) {
        val deadline = System.currentTimeMillis() + timeout
        while (true) {
            val found = device.wait(Until.findObject(by), timeout) ?: error("$by is missing")
            try {
                found.click()
                return
            } catch (_: StaleObjectException) {
                check(System.currentTimeMillis() < deadline) { "$by kept going stale" }
                device.waitForIdle()
            }
        }
    }

    private fun chooseDownloads() {
        clickWhenStable(By.desc("Show roots").pkg(FILES))
        Thread.sleep(400)
        if (!device.wait(Until.hasObject(By.text("Files in Downloads").pkg(FILES)), 1_000)) {
            clickWhenStable(By.res("android", "title").text("Downloads").pkg(FILES))
        }
        assertTrue("the picker shows Downloads", device.wait(Until.hasObject(By.text("Files in Downloads").pkg(FILES)), 15_000))
    }

    private fun pickFile(name: String) {
        if (device.wait(Until.findObject(By.text(name).pkg(FILES)), 3_000) == null) {
            chooseDownloads()
        }
        val listed = device.wait(Until.findObject(By.text(name).pkg(FILES)), 20_000) ?: error("$name is not offered by the file picker")
        listed.click()
        assertTrue("the file picker did not hand the app back", device.wait(Until.gone(By.pkg(FILES)), 20_000))
    }

    private fun fixture(assetName: String, downloadName: String, mime: String) {
        val bytes = testContext.assets.open("fixtures/$assetName").use { it.readBytes() }
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, downloadName)
            put(MediaStore.Downloads.MIME_TYPE, mime)
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        }
        val uri: Uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("cannot create $downloadName")
        context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) } ?: error("cannot write $downloadName")
    }

    @Before
    @After
    fun forgetFixtures() {
        for (name in DOWNLOADS) {
            device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='$name'")
            device.executeShellCommand("find /sdcard/Download -name '$name' -delete")
        }
    }

    private var setupSeen = 0

    @Before
    fun rememberSetupSeen() {
        setupSeen = runBlocking { app.settings.values.first().setupSeen }
    }

    @After
    fun leaveNoVault() {
        if (app.vault.stage.value != Stage.Unpaired) runBlocking { app.reset(PASSWORD) }
        runBlocking { app.settings.setSetupSeen(setupSeen) }
    }

    private fun startOnboarding() {
        if (app.vault.stage.value != Stage.Unpaired) runBlocking { app.reset(PASSWORD) }
        waitFor("createVault")
        waitFor("welcomeImport")
        compose.onNodeWithTag("welcomeImport").performClick()
        waitFor("newPassword")
        type("newPassword", PASSWORD)
        type("repeatPassword", PASSWORD)
        type("deviceName", "Import phone")
        compose.onNodeWithTag("create").performClick()
        waitFor("importFlow")
        waitFor("sourceTessera")
        waitFor("sourceKeepassxc")
        waitFor("sourceOnepassword")
        waitFor("sourceBitwarden")
    }

    private fun leaveSetupIfShown() {
        compose.waitUntil(60_000) { compose.exists("setup") || compose.exists("entries") }
        if (compose.exists("setup")) {
            waitFor("setupDone")
            compose.onNodeWithTag("setupDone").performScrollTo().performClick()
        }
        waitFor("entries")
    }

    private fun importFrom(sourceTag: String, assetName: String, downloadName: String, mime: String, needsPassword: Boolean) {
        startOnboarding()
        fixture(assetName, downloadName, mime)
        compose.onNodeWithTag(sourceTag).performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile(downloadName)
        if (needsPassword) {
            waitFor("importPassword")
            type("importPassword", PASSWORD)
            compose.onNodeWithTag("importContinue").performClick()
        }
        waitFor("importNext")
        compose.onNodeWithTag("importNext").performClick()
        compose.waitUntil(60_000) { compose.exists("importDeleteYes") || compose.exists("importDone") }
        if (compose.exists("importDeleteYes")) {
            compose.onNodeWithTag("importDeleteYes").performClick()
        }
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performScrollTo().performClick()
        leaveSetupIfShown()
    }

    private fun entries() = app.vault.entries.value

    @Test
    fun movingFromAnotherManagerImportsATesseraBackup() {
        val password = arguments.getString("password") ?: PASSWORD
        assertEquals(password, PASSWORD)
        importFrom("sourceTessera", "backup.tessera", "onboarding-backup.tessera", "application/vnd.tessera.vault", needsPassword = true)
        waitFor("entry:Backup login")
        val login = entries().single { it.title == "Backup login" }
        assertEquals("me@example.com", login.username)
        assertEquals("Work", login.groupName)
        assertTrue("the note entry comes along", entries().any { it.title == "Backup mail" })
    }

    @Test
    fun movingFromAnotherManagerImportsAKeePassXCFile() {
        importFrom("sourceKeepassxc", "keepassxc.xml", "onboarding-keepass.xml", "application/xml", needsPassword = false)
        waitFor("entry:Mail")
        val login = entries().single { it.title == "Mail" }
        assertEquals("KeePassXC", login.groupName)
    }

    @Test
    fun movingFromAnotherManagerImportsA1PasswordExport() {
        importFrom("sourceOnepassword", "onepassword.1pux", "onboarding-1password.1pux", "application/octet-stream", needsPassword = false)
        waitFor("entry:Mail")
        val login = entries().single { it.title == "Mail" }
        assertEquals("1Password", login.groupName)
        assertTrue("the note from the archive comes along", entries().any { it.title == "Wifi codes" })
    }

    @Test
    fun movingFromAnotherManagerImportsABitwardenExport() {
        importFrom("sourceBitwarden", "bitwarden.json", "onboarding-bitwarden.json", "application/json", needsPassword = false)
        waitFor("entry:Mail — Josué 📧")
        val login = entries().single { it.title == "Mail — Josué 📧" }
        assertEquals("Bitwarden", login.groupName)
        assertTrue("the secure note comes along", entries().any { it.title == "Secure note — 秘密" })
    }
}
