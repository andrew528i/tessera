package dev.panzer.tessera

import android.content.ContentValues
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsSelected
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
import org.junit.Assert.assertFalse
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
        val DOWNLOADS = listOf(
            "onboarding-backup.tessera", "onboarding-keepass.xml", "onboarding-1password.1pux", "onboarding-bitwarden.json",
            "onboarding-strong.xml", "onboarding-weak.xml", "onboarding-restricted.json", "onboarding-empty.json",
            "onboarding-damaged.xml", "onboarding-note.txt", "onboarding.kdbx", "onboarding-keyfile.kdbx", "onboarding.key",
        )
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

    private fun waitForEnabled(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) && runCatching { compose.onNodeWithTag(tag).assertIsEnabled() }.isSuccess }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not become enabled, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitImportOutcome() {
        try {
            compose.waitUntil(60_000) {
                compose.exists("importDeleteYes") || compose.exists("importDone") || compose.exists("importError") || compose.exists("importErrorTitle")
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the import did not finish, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
        if (compose.exists("importError") || compose.exists("importErrorTitle")) {
            throw AssertionError("the import failed, the screen shows:\n" + compose.onRoot().printToString())
        }
    }

    private fun type(tag: String, value: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(value)
    }

    private fun text(tag: String): String {
        val node = compose.onNodeWithTag(tag).fetchSemanticsNode()
        return node.config[SemanticsProperties.Text].joinToString("") { it.text }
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
        runBlocking { app.settings.setSetupSeen(0) }
    }

    @After
    fun leaveNoVault() {
        runCatching { runBlocking { app.reset(PASSWORD) } }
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
        compose.onNodeWithTag("create").performClick()
        waitFor("importFlow")
        waitFor("sourceTessera")
        waitFor("sourceKeepassxc")
        waitFor("sourceOnepassword")
        waitFor("sourceBitwarden")
    }

    private fun hideNextSteps() {
        waitFor("nextSteps")
        compose.onNodeWithTag("nextStepsHide").performClick()
        compose.waitUntil(10_000) { !compose.exists("nextSteps") }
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
        waitForEnabled("importNext")
        compose.onNodeWithTag("importNext").performClick()
        waitImportOutcome()
        if (compose.exists("importDeleteYes")) {
            compose.onNodeWithTag("importDeleteYes").performClick()
        }
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performScrollTo().performClick()
        hideNextSteps()
    }

    private fun startPicked(sourceTag: String, assetName: String, downloadName: String, mime: String) {
        startOnboarding()
        fixture(assetName, downloadName, mime)
        compose.onNodeWithTag(sourceTag).performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile(downloadName)
    }

    private fun finishToDone() {
        waitForEnabled("importNext")
        compose.onNodeWithTag("importNext").performClick()
        waitImportOutcome()
        if (compose.exists("importDeleteYes")) compose.onNodeWithTag("importDeleteYes").performClick()
        waitFor("importDone")
    }

    private fun leaveSummary() {
        compose.onNodeWithTag("importDone").performScrollTo().performClick()
        hideNextSteps()
    }

    @Test
    fun restoringFromABackupSaysWhatIsWrongWhereItIsWrong() {
        if (app.vault.stage.value != Stage.Unpaired) runBlocking { app.reset(PASSWORD) }
        waitFor("restoreVault")
        compose.onNodeWithTag("restoreVault").performClick()
        waitFor("restore")
        compose.onNodeWithTag("restore").performClick()
        waitFor("restoreFileProblem")
        type("restorePassword", "not the password")
        fixture("note.txt", "onboarding-note.txt", "text/plain")
        fixture("backup.tessera", "onboarding-backup.tessera", "application/vnd.tessera.vault")
        compose.onNodeWithTag("restoreChoose").performClick()
        pickFile("onboarding-note.txt")
        compose.waitUntil(10_000) { compose.exists("restoreFileProblem") && text("restoreFileProblem") == app.getString(R.string.core_not_a_backup) }

        compose.onNodeWithTag("restoreChoose").performClick()
        pickFile("onboarding-backup.tessera")
        waitFor("restoreMade")
        assertFalse("a good file clears the problem", compose.exists("restoreFileProblem"))
        compose.onNodeWithTag("restore").performClick()
        waitFor("restorePassword:problem")
        assertEquals(app.getString(R.string.restore_wrong_password), text("restorePassword:problem"))
        assertTrue("the file stays chosen", compose.exists("restoreMade"))
        assertEquals("nothing is set up by a failed try", Stage.Unpaired, app.vault.stage.value)
        type("restorePassword", PASSWORD)
        compose.onNodeWithTag("restore").performClick()
        hideNextSteps()
        waitFor("entry:Backup login")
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
        waitFor("entry:Git")
        assertEquals("Work / Servers", entries().single { it.title == "Server" }.groupName)
        assertEquals("Work", entries().single { it.title == "Git" }.groupName)
        assertTrue("unfiled entries stay in General", entries().single { it.title == "Mail" }.groupName == null)
    }

    @Test
    fun movingFromAnotherManagerImportsA1PasswordExport() {
        importFrom("sourceOnepassword", "onepassword.1pux", "onboarding-1password.1pux", "application/octet-stream", needsPassword = false)
        waitFor("entry:Mail")
        assertEquals("Personal", entries().single { it.title == "Mail" }.groupName)
        assertEquals("Work", entries().single { it.title == "Wifi codes" }.groupName)
        assertTrue("the note from the archive comes along", entries().any { it.title == "Wifi codes" })
    }

    @Test
    fun movingFromAnotherManagerImportsABitwardenExport() {
        importFrom("sourceBitwarden", "bitwarden.json", "onboarding-bitwarden.json", "application/json", needsPassword = false)
        waitFor("entry:Mail — Josué 📧")
        assertEquals("Work", entries().single { it.title == "Mail — Josué 📧" }.groupName)
        assertEquals("Личное", entries().single { it.title == "Secure note — 秘密" }.groupName)
    }

    @Test
    fun doneScreenShowsNoHealthLinkWhenImportedPasswordsAreStrong() {
        startPicked("sourceKeepassxc", "strong.xml", "onboarding-strong.xml", "application/xml")
        finishToDone()
        waitFor("importSummary")
        assertTrue(text("importSummary").startsWith("1 entry imported"))
        assertFalse("strong passwords show no health link", compose.exists("openHealth"))
        leaveSummary()
        waitFor("entry:Strong login")
    }

    @Test
    fun doneScreenShowsWhyWhenImportedPasswordsNeedReview() {
        startPicked("sourceKeepassxc", "weak.xml", "onboarding-weak.xml", "application/xml")
        finishToDone()
        waitFor("openHealth")
        waitFor("importHealthCounts")
        val counts = text("importHealthCounts")
        assertTrue("the counts say why: $counts", counts.contains("weak passwords") && counts.contains("reused passwords"))
        assertEquals("Review", text("openHealth"))
        leaveSummary()
        waitFor("entry:Weak one")
    }

    @Test
    fun wrongPasswordShowsOneLineAndTheKeyFileStaysOffTheMainPath() {
        startPicked("sourceKeepassxc", "keepassxc.kdbx", "onboarding.kdbx", "application/octet-stream")
        waitFor("importPassword")
        assertFalse("key file is hidden until needed", compose.exists("importChooseKeyFile"))
        assertFalse("no status line", compose.exists("keyFileChosen"))
        type("importPassword", "wrong-password")
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importError")
        assertEquals("Wrong password, or this file also needs a key file", text("importError"))
        waitFor("importChooseKeyFile")
        type("importPassword", "probe-pass")
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importNext")
    }

    @Test
    fun keyFileAppearsOnlyAfterOpeningFailsAndCanBeRemoved() {
        startOnboarding()
        fixture("keepassxc-keyfile.kdbx", "onboarding-keyfile.kdbx", "application/octet-stream")
        fixture("keepassxc.key", "onboarding.key", "application/octet-stream")
        compose.onNodeWithTag("sourceKeepassxc").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile("onboarding-keyfile.kdbx")
        waitFor("importPassword")
        type("importPassword", "probe-pass")
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importError")
        assertEquals("Wrong password, or this file also needs a key file", text("importError"))
        waitFor("importChooseKeyFile")
        compose.onNodeWithTag("importChooseKeyFile").performClick()
        pickFile("onboarding.key")
        waitFor("keyFileChosen")
        assertEquals("Key file: onboarding.key", text("keyFileChosen"))
        waitFor("removeKeyFile")
        compose.onNodeWithTag("removeKeyFile").performClick()
        compose.waitUntil(10_000) { !compose.exists("keyFileChosen") }
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importError")
        waitFor("importChooseKeyFile")
        compose.onNodeWithTag("importChooseKeyFile").performClick()
        pickFile("onboarding.key")
        waitFor("keyFileChosen")
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importNext")
    }

    @Test
    fun unsupportedFilesShowACalmTitleOneLineAndOneAction() {
        startPicked("sourceBitwarden", "bitwarden-restricted.json", "onboarding-restricted.json", "application/json")
        waitFor("importErrorTitle")
        assertEquals("This file opens only in Bitwarden", text("importErrorTitle"))
        assertEquals("Export again and choose “Password protected” JSON", text("importError"))
        waitFor("importHow")
        compose.onNodeWithTag("importHow").performClick()
        waitFor("importHowStep1")
        assertTrue(text("importHowStep1").contains("Bitwarden"))
        waitFor("importHowStep3")
        compose.onNodeWithTag("importChooseFile").assertIsDisplayed()
    }

    @Test
    fun damagedEmptyAndWrongFileStatesAreCalmToo() {
        startPicked("sourceKeepassxc", "damaged.xml", "onboarding-damaged.xml", "application/xml")
        waitFor("importErrorTitle")
        assertEquals("This file is damaged", text("importErrorTitle"))
        assertEquals("It could not be read. Export it again from the app that made it.", text("importError"))

        compose.onNodeWithTag("importBack").performClick()
        waitFor("sourceBitwarden")
        fixture("empty.json", "onboarding-empty.json", "application/json")
        compose.onNodeWithTag("sourceBitwarden").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile("onboarding-empty.json")
        waitFor("importErrorTitle")
        assertEquals("Nothing to import", text("importErrorTitle"))
        assertEquals("This file has no entries. Export it again from the app that made it.", text("importError"))

        compose.onNodeWithTag("importBack").performClick()
        waitFor("sourceTessera")
        fixture("note.txt", "onboarding-note.txt", "text/plain")
        compose.onNodeWithTag("sourceTessera").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile("onboarding-note.txt")
        waitFor("importErrorTitle")
        assertEquals("This file is not supported", text("importErrorTitle"))
        assertEquals("Choose a file exported from one of the apps above", text("importError"))
    }

    @Test
    fun importingIntoAnExistingVaultDefaultsToKeepingFolders() {
        if (app.vault.stage.value != Stage.Unpaired) runBlocking { app.reset(PASSWORD) }
        waitFor("createVault")
        compose.onNodeWithTag("createVault").performClick()
        waitFor("newPassword")
        type("newPassword", PASSWORD)
        type("repeatPassword", PASSWORD)
        compose.onNodeWithTag("create").performClick()
        hideNextSteps()
        compose.onNodeWithTag("settings").performClick()
        waitFor("importBackup")
        fixture("keepassxc.xml", "onboarding-keepass.xml", "application/xml")
        compose.onNodeWithTag("importBackup").performScrollTo().performClick()
        waitFor("sourceKeepassxc")
        compose.onNodeWithTag("sourceKeepassxc").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile("onboarding-keepass.xml")
        waitFor("importNext")
        compose.onNodeWithTag("importNext").performClick()
        waitFor("importConfirm")
        compose.onNodeWithTag("placeFolders").assertIsSelected()
        compose.onNodeWithTag("importConfirm").performClick()
        waitFor("importDeleteYes")
        compose.onNodeWithTag("importDeleteYes").performClick()
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performScrollTo().performClick()
        waitFor("entry:Git")
        assertEquals("Work / Servers", entries().single { it.title == "Server" }.groupName)
    }
}
