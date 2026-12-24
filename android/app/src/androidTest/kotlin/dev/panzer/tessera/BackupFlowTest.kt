package dev.panzer.tessera

import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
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
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.TesseraFile
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
    private val file = TesseraFile.exportName()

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
        compose.onNodeWithTag(tag).performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun chooseDownloads() {
        clickWhenStable(By.desc("Show roots").pkg(FILES))
        Thread.sleep(400)
        if (!device.wait(Until.hasObject(By.text("Files in Downloads").pkg(FILES)), 1_000)) {
            clickWhenStable(By.res("android", "title").text("Downloads").pkg(FILES))
        }
        assertTrue("the picker shows Downloads", device.wait(Until.hasObject(By.text("Files in Downloads").pkg(FILES)), 15_000))
        device.wait(Until.gone(By.text("Save to").pkg(FILES)), 5_000)
    }

    private fun chooseDocuments() {
        clickWhenStable(By.desc("Show roots").pkg(FILES))
        Thread.sleep(400)
        for (attempt in 0 until 5) {
            val internal = device.wait(Until.findObject(By.textStartsWith("sdk_").pkg(FILES)), 5_000)
                ?: device.findObjects(By.res("android", "title")).firstOrNull { it.text != null && it.text != "Downloads" && it.text != "Recent" }
            if (internal != null) {
                runCatching { internal.click() }.onFailure { device.waitForIdle() }
            }
            if (device.wait(Until.hasObject(By.text("Documents").pkg(FILES)), 2_000)) {
                break
            }
        }
        clickWhenStable(By.text("Documents").pkg(FILES))
    }

    private fun pickFile(name: String = file) {
        if (device.wait(Until.findObject(By.text(name).pkg(FILES)), 3_000) == null) {
            chooseDownloads()
        }
        val listed = device.wait(Until.findObject(By.text(name).pkg(FILES)), 20_000) ?: error("$name is not offered by the file picker")
        listed.click()
        closed()
    }

    private fun writeDownloadBytes(name: String, content: ByteArray, mime: String = "application/xml"): Uri {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            put(MediaStore.Downloads.MIME_TYPE, mime)
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        }
        val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("cannot create $name")
        context.contentResolver.openOutputStream(uri)?.use { it.write(content) } ?: error("cannot write $name")
        return uri
    }

    private fun writeDownload(name: String, content: String, mime: String = "application/xml") {
        writeDownloadBytes(name, content.toByteArray(), mime)
    }

    private fun closed() {
        assertTrue("the file picker did not hand the app back", device.wait(Until.gone(By.pkg(FILES)), 20_000))
    }

    private fun clickWhenStable(by: BySelector, timeout: Long = 15_000) {
        val deadline = System.currentTimeMillis() + timeout
        while (true) {
            val object0 = device.wait(Until.findObject(by), timeout) ?: error("$by is missing")
            try {
                object0.click()
                return
            } catch (_: StaleObjectException) {
                check(System.currentTimeMillis() < deadline) { "$by kept going stale" }
                device.waitForIdle()
            }
        }
    }

    @Before
    @After
    fun forgetBackups() {
        device.executeShellCommand("content delete --uri content://media/external/downloads --where glob('tessera-*.tessera',_display_name)")
        device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='opened.tessera'")
        device.executeShellCommand("find /sdcard/Download -name tessera-*.tessera -delete")
        device.executeShellCommand("find /sdcard/Download -name opened.tessera -delete")
        device.executeShellCommand("find /sdcard/Documents -name tessera-*.tessera -delete")
        device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='keepass-import.xml'")
        device.executeShellCommand("find /sdcard/Download -name keepass-import.xml -delete")
        device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='chrome-import.csv'")
        device.executeShellCommand("find /sdcard/Download -name chrome-import.csv -delete")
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
        val name = device.wait(Until.findObject(By.clazz("android.widget.EditText").res("android", "title").pkg(FILES)), 60_000) ?: error("the save dialog did not open")
        assertEquals("the backup is named after today", file, name.text)
        if (!device.hasObject(By.text("Files in Downloads").pkg(FILES))) {
            chooseDownloads()
        }
        clickWhenStable(By.res("android", "button1").pkg(FILES))
        closed()
        waitForText("Exported")
        compose.waitUntil(15_000) { compose.onAllNodes(hasText("Exported", substring = true)).fetchSemanticsNodes().isEmpty() }
        val listed = device.executeShellCommand("ls /sdcard/Download")
        assertTrue("the backup is written, Downloads holds: $listed", listed.lines().any { it.trim() == file })

        openSettingsRow("resetPhone")
        waitFor("resetAlone")
        compose.onNodeWithTag("resetConfirm").performClick()
        waitFor("createVault")
        assertEquals(Stage.Unpaired, app.vault.stage.value)
        assertTrue("nothing of the old vault is left", app.vault.entries.value.isEmpty() && app.generated.items.value.isEmpty())

        compose.onNodeWithTag("createVault").performClick()
        waitFor("newPassword")
        type("newPassword", password)
        type("repeatPassword", password)
        type("deviceName", "Restored phone")
        compose.onNodeWithTag("create").performClick()
        waitFor("bring")
        compose.onNodeWithTag("bringTessera").performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performClick()
        pickFile()
        waitFor("importPassword")
        type("importPassword", "not the password")
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importError")
        assertEquals(Stage.Unpaired, app.vault.stage.value)
        type("importPassword", password)
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importNext")
        waitFor("sectionToggle:new")
        assertFalse("a fresh vault shows no conflicts", compose.exists("sectionToggle:conflicts"))
        compose.onNodeWithTag("importNext").performClick()
        waitFor("importConfirm")
        compose.onNodeWithTag("importConfirm").performClick()
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performClick()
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
        waitFor("sourceTessera")
        compose.onNodeWithTag("sourceTessera").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile()
        waitFor("importPassword")
        type("importPassword", password)
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importNext")
        compose.onNodeWithTag("importNext").assertIsNotEnabled()
        repeat(4) { compose.onNodeWithTag("importBack").performClick() }
        waitFor("trashList")
        assertEquals("importing the same backup again adds nothing", restored.map { it.title }.sorted(), app.vault.entries.value.map { it.title }.sorted())

        val xmlName = "keepass-import.xml"
        writeDownload(xmlName, """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<KeePassFile>
  <Meta><DatabaseName>Import test</DatabaseName></Meta>
  <Root><Group><UUID>F69os494TDK6douojK65vQ==</UUID><Name>Passwords</Name><Entry>
    <UUID>AAECAwQFBgcICQoLDA0ODw==</UUID>
    <String><Key>Title</Key><Value>Imported login</Value></String>
    <String><Key>UserName</Key><Value>me@example.com</Value></String>
    <String><Key>Password</Key><Protected>True</Protected><Value>correct-horse-9</Value></String>
  </Entry></Group></Root>
</KeePassFile>""".trimIndent())
        openSettingsRow("importBackup")
        waitFor("sourceKeepassxc")
        compose.onNodeWithTag("sourceKeepassxc").performScrollTo().performClick()
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performClick()
        pickFile(xmlName)
        waitFor("importNext")
        waitFor("importRow:uuid:AAECAwQFBgcICQoLDA0ODw==")
        waitForText("Import 1 entry")
        compose.onNodeWithTag("importNext").performClick()
        waitFor("importConfirm")
        compose.onNodeWithTag("importConfirm").performClick()
        waitFor("importDeleteYes")
        compose.onNodeWithTag("importDeleteYes").performClick()
        waitFor("importDone")
        waitForText("1 entry imported")
        compose.onNodeWithTag("importDone").performScrollTo().performClick()
        waitFor("entry:Imported login")
        val importedActivity = runBlocking { app.vault.activity().first() }
        openSettingsRow("journal")
        waitFor("journal")
        waitFor("undo:${importedActivity.id}")
        compose.onNodeWithTag("undo:${importedActivity.id}").performScrollTo().performClick()
        waitForText("will move to the trash")
        compose.onNodeWithTag("undoConfirm").performClick()
        waitFor("undone:${importedActivity.id}")
        assertFalse("the undone entry goes to the trash", app.vault.entries.value.any { it.title == "Imported login" })
    }

    @Test
    fun aChromeExportImportsWithItsSource() {
        val password = arguments.getString("password") ?: "correct horse battery"
        startReviewVault(password)
        val name = "chrome-import.csv"
        writeDownload(name, "name,url,username,password,note\nBrowser Site,https://browser.example/login,alice,secret-from-browser,Imported note\n", "text/csv")
        openSettingsRow("importBackup")
        waitFor("sourceOtherBrowsers")
        compose.onNodeWithTag("sourceOtherBrowsers").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("sourceChrome")
        compose.onNodeWithTag("sourceChrome").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        pickFile(name)
        waitFor("importNext")
        waitForText("Browser Site")
        compose.onNodeWithTag("importNext").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importConfirm")
        compose.onNodeWithTag("importConfirm").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importDeleteYes")
        compose.onNodeWithTag("importDeleteYes").performClick()
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("entry:Browser Site")
        val entry = app.vault.entries.value.single { it.title == "Browser Site" }
        assertEquals("Chrome", entry.groupName)
        assertEquals("alice", entry.username)
    }

    private fun startReviewVault(password: String, setup: suspend () -> Unit = {}) {
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) app.reset(password)
            app.vault.createVault(password, "Review phone")
            app.settings.setSetupSeen(SETUP_VERSION)
            setup()
            app.vault.enter()
        }
        waitFor("settings")
    }

    private fun importXml(name: String = "keepass-import.xml") {
        openSettingsRow("importBackup")
        waitFor("sourceKeepassxc")
        compose.onNodeWithTag("sourceKeepassxc").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        pickFile(name)
        waitFor("importNext")
    }

    private fun finishXmlImport(deleteSource: Boolean = true) {
        compose.onNodeWithTag("importNext").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importConfirm")
        compose.onNodeWithTag("importConfirm").performSemanticsAction(SemanticsActions.OnClick)
        if (deleteSource) {
            waitFor("importDeleteYes")
            compose.onNodeWithTag("importDeleteYes").performClick()
        }
        waitFor("importDone")
        compose.onNodeWithTag("importDone").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun xml(entries: String, recycle: String = "") = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<KeePassFile>
  <Meta><DatabaseName>Import test</DatabaseName></Meta>
  <Root>
    <Group><UUID>F69os494TDK6douojK65vQ==</UUID><Name>Passwords</Name>$entries</Group>
    $recycle
  </Root>
</KeePassFile>""".trimIndent()

    private fun entry(uuid: String, title: String, username: String, password: String) = """
        <Entry>
          <UUID>$uuid</UUID>
          <String><Key>Title</Key><Value>$title</Value></String>
          <String><Key>UserName</Key><Value>$username</Value></String>
          <String><Key>Password</Key><Protected>True</Protected><Value>$password</Value></String>
        </Entry>"""

    @Test
    fun untickingAnEntryLeavesItOut() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        startReviewVault(password!!)
        writeDownload(
            "keepass-import.xml",
            xml(entry("AAECAwQFBgcICQoLDA0ODw==", "Keep login", "keep@example.com", "keep-secret") + entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Drop login", "drop@example.com", "drop-secret")),
        )
        importXml()
        waitFor("importRow:uuid:AAECAwQFBgcICQoLDA0ODw==")
        waitForText("2 entries")
        compose.onNodeWithTag("importCheck:uuid:AQEBAQEBAQEBAQEBAQEBAQ==").performSemanticsAction(SemanticsActions.OnClick)
        waitForText("Import 1 entry")
        finishXmlImport()
        waitFor("entry:Keep login")
        assertFalse("the unticked entry is not imported", app.vault.entries.value.any { it.title == "Drop login" })
        assertEquals(setOf("Keep login"), app.vault.entries.value.map { it.title }.toSet())
    }

    @Test
    fun aRecycleBinEntryIsUncheckedAndCanBeTicked() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        startReviewVault(password!!)
        val recycle = """
            <Group><UUID>AgICAgICAgICAgICAgICAg==</UUID><Name>Recycle Bin</Name>${entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Recycled login", "old@example.com", "old-secret")}</Group>
        """.trimIndent()
        writeDownload("keepass-import.xml", xml(entry("AAECAwQFBgcICQoLDA0ODw==", "Fresh login", "new@example.com", "new-secret"), recycle))
        importXml()
        waitFor("importRow:uuid:AAECAwQFBgcICQoLDA0ODw==")
        waitFor("sectionToggle:recycle")
        waitForText("2 logins")
        waitForText("Deselect all")
        assertFalse("the recycle section starts collapsed", compose.exists("importRow:uuid:AQEBAQEBAQEBAQEBAQEBAQ=="))
        compose.onNodeWithTag("sectionToggle:recycle").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importRow:uuid:AQEBAQEBAQEBAQEBAQEBAQ==")
        waitForText("Import 1 entry")
        compose.onNodeWithTag("importCheck:uuid:AQEBAQEBAQEBAQEBAQEBAQ==").performSemanticsAction(SemanticsActions.OnClick)
        waitForText("Import 2 entries")
        finishXmlImport()
        waitFor("entry:Fresh login")
        waitFor("entry:Recycled login")
        assertEquals(setOf("Fresh login", "Recycled login"), app.vault.entries.value.map { it.title }.toSet())
    }

    @Test
    fun conflictRowsOfferOnlyTheThreeChoicesAndPlainFieldNames() {
        val password = arguments.getString("password") ?: "correct horse battery"
        startReviewVault(password) {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Mail", false),
                    FieldValue("username", "me@example.com", false),
                    FieldValue("password", "old-secret", true),
                    FieldValue("notes", "Old note", false),
                    FieldValue("urls", "https://old.example.com", false),
                ),
                null,
            )
        }
        waitFor("entry:Mail")
        val uuid = "AAECAwQFBgcICQoLDA0ODw=="
        val fresh = "AQEBAQEBAQEBAQEBAQEBAQ=="
        val conflict = """<Entry>
            <UUID>$uuid</UUID>
            <String><Key>Title</Key><Value>Mail</Value></String>
            <String><Key>UserName</Key><Value>me@example.com</Value></String>
            <String><Key>Password</Key><Protected>True</Protected><Value>new-secret</Value></String>
            <String><Key>Notes</Key><Value>Imported note</Value></String>
            <String><Key>URL</Key><Value>https://mail.example.com</Value></String>
          </Entry>"""
        writeDownload("keepass-import.xml", xml(conflict + entry(fresh, "Fresh login", "fresh@example.com", "fresh-secret")))
        importXml()
        waitFor("conflictChoice:uuid:$uuid:keepBoth")
        assertTrue(compose.exists("conflictChoice:uuid:$uuid:replace"))
        assertTrue(compose.exists("conflictChoice:uuid:$uuid:skip"))
        assertFalse("the conflict section has no bulk selection", compose.exists("sectionSelect:conflicts"))
        val conflictConfig = compose.onNodeWithTag("importRow:uuid:$uuid").fetchSemanticsNode().config
        assertTrue("a conflict row has no checkmark control", conflictConfig.getOrNull(SemanticsProperties.ToggleableState) == null)
        waitForText("Changed: Notes, Password, Websites")
        assertFalse("the review text has no raw field names", compose.onAllNodes(hasText("urls", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        assertFalse("a conflict row has no checkmark control", compose.exists("importCheck:uuid:$uuid"))
        val freshConfig = compose.onNodeWithTag("importCheck:uuid:$fresh").fetchSemanticsNode().config
        assertTrue("a normal row keeps its checkmark", freshConfig.getOrNull(SemanticsProperties.ToggleableState) != null)
    }

    @Test
    fun conflictChoicesNeverRunOffTheScreenInRussian() {
        val password = arguments.getString("password") ?: "correct horse battery"
        device.executeShellCommand("cmd locale set-app-locales dev.panzer.tessera.debug --locales ru")
        try {
            Thread.sleep(800)
            startReviewVault(password) {
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Mail", false),
                        FieldValue("username", "me@example.com", false),
                        FieldValue("password", "old-secret", true),
                    ),
                    null,
                )
            }
            waitFor("entry:Mail")
            val uuid = "AAECAwQFBgcICQoLDA0ODw=="
            writeDownload(
                "keepass-import.xml",
                xml(
                    """<Entry>
                      <UUID>$uuid</UUID>
                      <String><Key>Title</Key><Value>Mail</Value></String>
                      <String><Key>UserName</Key><Value>me@example.com</Value></String>
                      <String><Key>Password</Key><Protected>True</Protected><Value>new-secret</Value></String>
                    </Entry>""" + entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Fresh login", "fresh@example.com", "fresh-secret"),
                ),
            )
            importXml()
            waitFor("conflictChoice:uuid:$uuid:skip")
            waitForText("Оставить оба")
            val rootRight = compose.onRoot().fetchSemanticsNode().boundsInRoot.right
            for (choice in listOf("keepBoth", "replace", "skip")) {
                val bounds = compose.onNodeWithTag("conflictChoice:uuid:$uuid:$choice").fetchSemanticsNode().boundsInRoot
                assertTrue("$choice is fully on screen: ${bounds.right} <= $rootRight", bounds.right <= rootRight)
                assertTrue("$choice starts on the content edge: ${bounds.left}", bounds.left > 0f)
            }
        } finally {
            device.executeShellCommand("cmd locale set-app-locales dev.panzer.tessera.debug --locales \"\"")
        }
    }

    @Test
    fun aConflictReplacedCanBeUndoneFromTheJournal() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        startReviewVault(password!!) {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", "Mail", false), FieldValue("username", "me@example.com", false), FieldValue("password", "old-secret", true)),
                null,
            )
        }
        waitFor("entry:Mail")
        val uuid = "AAECAwQFBgcICQoLDA0ODw=="
        writeDownload("keepass-import.xml", xml(entry(uuid, "Mail", "me@example.com", "new-secret")))
        importXml()
        waitFor("conflictChoice:uuid:$uuid:replace")
        compose.onNodeWithTag("conflictChoice:uuid:$uuid:replace").performSemanticsAction(SemanticsActions.OnClick)
        waitForText("Import 1 entry")
        finishXmlImport()
        waitFor("entry:Mail")
        val mail = app.vault.entries.value.single { it.title == "Mail" }
        assertEquals("new-secret", runBlocking { app.vault.item(mail.id) }.fields.first { it.name == "password" }.value)
        val activity = runBlocking { app.vault.activity().first() }
        openSettingsRow("journal")
        waitFor("journal")
        waitFor("logArea:import")
        compose.onNodeWithTag("logArea:import").performSemanticsAction(SemanticsActions.OnClick)
        compose.waitUntil(15_000) { compose.onAllNodes(hasTestTag("undo:${activity.id}"), useUnmergedTree = true).fetchSemanticsNodes().size == 1 }
        compose.onNodeWithTag("undo:${activity.id}").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitForText("go back to their previous version")
        compose.onNodeWithTag("undoConfirm").performClick()
        waitFor("undone:${activity.id}")
        assertEquals("old-secret", runBlocking { app.vault.item(mail.id) }.fields.first { it.name == "password" }.value)
    }

    @Test
    fun applyToAllSkipLeavesEveryConflictOut() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        startReviewVault(password!!) {
            app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Gmail", false), FieldValue("username", "me@example.com", false), FieldValue("password", "local-gmail", true)), null)
            app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Mail", false), FieldValue("username", "me@example.com", false), FieldValue("password", "local-mail", true)), null)
        }
        waitFor("entry:Gmail")
        writeDownload(
            "keepass-import.xml",
            xml(
                entry("AAECAwQFBgcICQoLDA0ODw==", "Gmail", "me@example.com", "backup-gmail") +
                    entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Mail", "me@example.com", "backup-mail") +
                    entry("AgICAgICAgICAgICAgICAg==", "Fresh login", "fresh@example.com", "fresh-secret"),
            ),
        )
        importXml()
        waitFor("applyAll:skip")
        compose.onNodeWithTag("applyAll:skip").performSemanticsAction(SemanticsActions.OnClick)
        waitForText("Import 1 entry")
        finishXmlImport()
        waitFor("entry:Fresh login")
        assertEquals("local-gmail", runBlocking { app.vault.item(app.vault.entries.value.single { it.title == "Gmail" }.id) }.fields.first { it.name == "password" }.value)
        assertEquals("local-mail", runBlocking { app.vault.item(app.vault.entries.value.single { it.title == "Mail" }.id) }.fields.first { it.name == "password" }.value)
        assertTrue(app.vault.entries.value.any { it.title == "Fresh login" })
        assertEquals(3, app.vault.entries.value.size)
    }

    @Test
    fun searchNarrowsTheReviewList() {
        val password = arguments.getString("password")
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null && password != null)
        startReviewVault(password!!)
        writeDownload(
            "keepass-import.xml",
            xml(entry("AAECAwQFBgcICQoLDA0ODw==", "Alpha login", "alpha@example.com", "a-secret") + entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Beta login", "beta@example.com", "b-secret")),
        )
        importXml()
        waitFor("importRow:uuid:AAECAwQFBgcICQoLDA0ODw==")
        waitFor("importRow:uuid:AQEBAQEBAQEBAQEBAQEBAQ==")
        compose.onNodeWithTag("search").performTextInput("Alpha")
        compose.waitUntil(10_000) { !compose.exists("importRow:uuid:AQEBAQEBAQEBAQEBAQEBAQ==") }
        assertTrue(compose.exists("importRow:uuid:AAECAwQFBgcICQoLDA0ODw=="))
        waitForText("Import 2 entries")
    }

    @Test
    fun reviewSectionHeadersShareTheContentLeftEdge() {
        val password = arguments.getString("password") ?: "correct horse battery"
        startReviewVault(password) {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", "Already login", false), FieldValue("username", "already@example.com", false), FieldValue("password", "already-secret", true)),
                null,
            )
        }
        writeDownload(
            "keepass-import.xml",
            xml(
                entry("AAECAwQFBgcICQoLDA0ODw==", "Already login", "already@example.com", "already-secret") +
                    entry("AQEBAQEBAQEBAQEBAQEBAQ==", "Fresh login", "fresh@example.com", "fresh-secret"),
            ),
        )
        importXml()
        waitFor("sectionToggle:copies")
        waitFor("sectionToggle:new")
        val summary = compose.onNode(hasText("2 logins"), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot.left
        val copies = compose.onNode(hasText("ALREADY IN TESSERA · 1"), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot.left
        val fresh = compose.onNode(hasText("NEW ENTRIES · 1"), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot.left
        assertTrue("Already in Tessera starts on the content edge: $summary vs $copies", Math.abs(summary - copies) <= 1f)
        assertTrue("New entries starts on the content edge: $summary vs $fresh", Math.abs(summary - fresh) <= 1f)
    }

    @Test
    fun aWaitStartedInOneMasterPasswordFormHoldsInTheOthers() {
        val password = arguments.getString("password") ?: "correct horse battery"
        startReviewVault(password)
        openSettingsRow("exportBackup")
        waitFor("exportPassword")
        repeat(3) {
            type("exportPassword", "not the password")
            compose.waitUntil(30_000) { compose.onNodeWithTag("exportConfirm").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Disabled) == null }
            compose.onNodeWithTag("exportConfirm").performClick()
            waitFor("exportError")
        }
        waitForText("Try again in")
        compose.onNodeWithText(app.getString(R.string.backup_cancel)).performClick()
        openSettingsRow("changePassword")
        waitFor("currentPassword")
        type("currentPassword", password)
        type("newPassword", "a new password")
        type("repeatPassword", "a new password")
        compose.onNodeWithTag("changeError").assertTextContains("Try again in", substring = true)
        compose.onNodeWithTag("confirmChange").assertIsNotEnabled()
        compose.waitUntil(15_000) { !compose.exists("changeError") }
        compose.onNodeWithTag("confirmChange").assertIsEnabled()
        runBlocking { app.vault.checkPassword(password) }
    }

    @Test
    fun aBackupSavedToDocumentsKeepsItsExtension() {
        val password = arguments.getString("password") ?: "correct horse battery"
        device.executeShellCommand("mkdir -p /sdcard/Documents")
        startReviewVault(password)
        openSettingsRow("exportBackup")
        waitFor("exportPassword")
        type("exportPassword", password)
        compose.onNodeWithTag("exportConfirm").performClick()
        val name = device.wait(Until.findObject(By.clazz("android.widget.EditText").res("android", "title").pkg(FILES)), 60_000) ?: error("the save dialog did not open")
        assertEquals("the backup is named after today", file, name.text)
        chooseDocuments()
        clickWhenStable(By.res("android", "button1").pkg(FILES))
        closed()
        waitForText("Exported")
        val listed = device.executeShellCommand("ls /sdcard/Documents")
        assertTrue("the backup keeps .tessera in Documents, which holds: $listed", listed.lines().any { it.trim() == file })
    }

    @Test
    fun aTesseraFileOpenedFromAnotherAppLandsInTheImportReview() {
        val password = arguments.getString("password") ?: "correct horse battery"
        startReviewVault(password) {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", "Opened login", false), FieldValue("username", "opened@example.com", false), FieldValue("password", "opened-secret", true)),
                null,
            )
        }
        waitFor("entry:Opened login")
        val data = runBlocking { app.vault.exportBackup(password) }
        val uri = writeDownloadBytes("opened.tessera", data, TesseraFile.MIME)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, TesseraFile.MIME)
        assertEquals("VIEW of a .tessera file resolves to Tessera", MainActivity::class.java.name, context.packageManager.resolveActivity(view, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.name)
        val send = Intent(Intent.ACTION_SEND).setType(TesseraFile.MIME).putExtra(Intent.EXTRA_STREAM, uri)
        val sendHandlers = context.packageManager.queryIntentActivities(send, PackageManager.MATCH_DEFAULT_ONLY)
        assertTrue("SEND of a .tessera file offers Tessera, offered: ${sendHandlers.map { it.activityInfo.name }}", sendHandlers.any { it.activityInfo.name == MainActivity::class.java.name })
        compose.runOnUiThread { context.startActivity(Intent(view).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)) }
        waitFor("importPassword")
        waitForText("opened.tessera")
        type("importPassword", password)
        compose.onNodeWithTag("importContinue").performClick()
        waitFor("importNext")
        waitFor("sectionToggle:copies")
        waitFor("importReviewSummary")
    }
}
