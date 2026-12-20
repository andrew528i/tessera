package dev.panzer.tessera

import android.content.ContentValues
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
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
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.ImportFormat
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class Wave5MTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val device = UiDevice.getInstance(instrumentation)
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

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

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(LeavesNoEntries()).around(compose)

    private companion object {
        const val PREVIEW_FILE = "wave5m-preview-preview.tessera"
        const val FILES = "com.google.android.documentsui"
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

    private fun shown(text: String) =
        compose.onAllNodes(hasText(text, substring = true, ignoreCase = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { shown(text) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$text\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun login(title: String, username: String, secret: String, group: String? = null): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(FieldValue("title", title, false), FieldValue("username", username, false), FieldValue("password", secret, true)),
            group,
        )
    }

    private fun hold(tag: String) {
        compose.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("holdMenu", millis = 5_000)
    }

    private fun removeGroups(vararg names: String) = runBlocking {
        app.vault.groups.value.filter { it.name in names }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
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
        val picker = device.wait(Until.findObject(By.desc("Show roots")), 20_000)
        assertTrue("the file picker opens", picker != null)
        var listed = device.wait(Until.findObject(By.text(name)), 3_000)
        if (listed == null) {
            chooseDownloads()
            listed = device.wait(Until.findObject(By.text(name)), 20_000)
        }
        if (listed == null) error("$name is not offered by the file picker")
        listed.click()
        assertTrue("the file picker did not hand the app back", device.wait(Until.gone(By.desc("Show roots")), 20_000))
    }

    private fun writeDownload(name: String, bytes: ByteArray) {
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream")
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        }
        val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("cannot create $name")
        context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) } ?: error("cannot write $name")
    }

    @Before
    @After
    fun cleanFiles() {
        device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='$PREVIEW_FILE'")
        device.executeShellCommand("find /sdcard/Download -name '$PREVIEW_FILE' -delete")
    }

    @Test
    fun deletingAGroupMovesItsEntriesWhereChosenAndUndoRestoresThem() {
        val source = runBlocking { app.vault.createGroup("Delete source") }
        val target = runBlocking { app.vault.createGroup("Delete target") }
        login("Delete mover", "mover@example.com", "delete-mover-Secret", source)
        login("Delete stayer", "stayer@example.com", "delete-stayer-Secret", target)
        try {
            waitFor("entries")
            waitFor("group:Delete source")
            hold("group:Delete source")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            waitForText("Delete the group “Delete source”?")
            waitForText("It has 1 entry.")
            compose.onNodeWithTag("deleteTarget:Delete target").performClick()
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitForText("Group “Delete source” deleted · 1 entry moved to Delete target")
            waitForText("Undo")
            waitGone("group:Delete source")
            compose.waitUntil(10_000) { app.vault.entries.value.single { it.title == "Delete mover" }.groupId == target }
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) {
                val restored = app.vault.groups.value.firstOrNull { it.name == "Delete source" }
                restored != null && app.vault.entries.value.single { it.title == "Delete mover" }.groupId == restored.id
            }
            waitFor("group:Delete source")

            hold("group:Delete source")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            compose.onNodeWithTag("deleteToTrash").performClick()
            waitForText("Restorable for 30 days")
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitForText("Group “Delete source” deleted · 1 entry moved to the trash")
            waitGone("group:Delete source")
            compose.waitUntil(10_000) { app.vault.entries.value.none { it.title == "Delete mover" } }
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) {
                val restored = app.vault.groups.value.firstOrNull { it.name == "Delete source" }
                restored != null && app.vault.entries.value.any { it.title == "Delete mover" && it.groupId == restored.id }
            }
        } finally {
            removeGroups("Delete source", "Delete target")
        }
    }

    @Test
    fun anEmptyGroupGetsThePlainConfirmation() {
        runBlocking { app.vault.createGroup("Delete empty") }
        try {
            waitFor("entries")
            waitFor("group:Delete empty")
            hold("group:Delete empty")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            assertTrue("an empty group has no count or choices", !compose.exists("deleteGroupCount") && !compose.exists("deleteMoveTo") && !compose.exists("deleteToTrash"))
            compose.onNodeWithTag("cancelDeleteGroup").performClick()
            waitGone("confirmDeleteGroup")
            assertTrue("cancelling keeps the group", compose.exists("group:Delete empty"))
            hold("group:Delete empty")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitGone("group:Delete empty")
        } finally {
            removeGroups("Delete empty")
        }
    }

    @Test
    fun selectingSeveralEntriesMovesTrashesAndSelectsAllUnderSearch() {
        val work = runBlocking { app.vault.createGroup("Select work") }
        val home = runBlocking { app.vault.createGroup("Select home") }
        login("Sel Alpha", "alpha@example.com", "select-alpha-Secret", work)
        login("Sel Beta", "beta@example.com", "select-beta-Secret", work)
        login("Sel Gamma", "gamma@example.com", "select-gamma-Secret", home)
        login("Sel Plain", "plain@example.com", "select-plain-Secret")
        try {
            waitFor("entries")
            waitFor("group:Select work")
            hold("entry:Sel Alpha")
            verify(compose.exists("hold:select"), "the hold menu offers Select")
            val selectTop = compose.onNodeWithTag("hold:select").fetchSemanticsNode().boundsInRoot.top
            for (tag in listOf("copy:username", "copy:password")) {
                if (compose.exists(tag)) {
                    assertTrue("Select is the first item of the hold menu", selectTop < compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot.top)
                }
            }
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            waitForText("1 selected")
            assertTrue("the add button is hidden while selecting", !compose.exists("add"))
            compose.onNodeWithTag("entry:Sel Beta").performClick()
            waitForText("2 selected")
            compose.onNodeWithTag("entry:Sel Beta").assertIsOn()
            compose.onNodeWithTag("entry:Sel Gamma").performSemanticsAction(SemanticsActions.OnLongClick)
            waitForText("3 selected")
            compose.onNodeWithTag("entry:Sel Alpha").performClick()
            waitForText("2 selected")

            compose.onNodeWithTag("search").performTextInput("alpha")
            waitFor("entry:Sel Alpha")
            waitGone("entry:Sel Beta")
            compose.onNodeWithTag("selectionAll").performClick()
            waitForText("1 selected")
            compose.onNodeWithTag("entry:Sel Alpha").assertIsOn()
            compose.onNodeWithTag("search").performTextClearance()
            waitFor("entry:Sel Gamma")

            compose.onNodeWithTag("selectionMove").performClick()
            waitFor("moveTo:Select home")
            assertTrue("the picker offers General", compose.exists("moveTo:none"))
            assertTrue("the group the entries are already in is left out", !compose.exists("moveTo:Select work"))
            compose.onNodeWithTag("moveTo:Select home").performClick()
            waitForText("1 entry moved to Select home")
            waitForText("Undo")
            compose.waitUntil(10_000) { app.vault.entries.value.single { it.title == "Sel Alpha" }.groupId == home }
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) { app.vault.entries.value.single { it.title == "Sel Alpha" }.groupId == work }
            waitGone("selectionBar")

            hold("entry:Sel Alpha")
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            compose.onNodeWithTag("entry:Sel Beta").performClick()
            waitForText("2 selected")
            compose.onNodeWithTag("selectionTrash").performClick()
            waitForText("2 entries moved to the trash")
            compose.waitUntil(10_000) { app.vault.entries.value.none { it.title == "Sel Alpha" || it.title == "Sel Beta" } }
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) {
                app.vault.entries.value.any { it.title == "Sel Alpha" && it.groupId == work } &&
                    app.vault.entries.value.any { it.title == "Sel Beta" && it.groupId == work }
            }

            hold("entry:Sel Gamma")
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            compose.onNodeWithTag("selectionClose").performClick()
            waitGone("selectionBar")

            hold("entry:Sel Gamma")
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
            waitGone("selectionBar")

            compose.onNodeWithTag("search").performTextInput("plain")
            waitFor("entry:Sel Plain")
            hold("entry:Sel Plain")
            compose.onNodeWithTag("hold:select").performClick()
            waitFor("selectionBar")
            compose.onNodeWithTag("selectionMove").performClick()
            waitFor("moveTo:Select work")
            assertTrue("General is left out when every selected entry is already there", !compose.exists("moveTo:none"))
            compose.onNodeWithTag("moveTo:Select home").performClick()
            waitForText("1 entry moved to Select home")
            waitForText("Undo")
            compose.waitUntil(10_000) { app.vault.entries.value.single { it.title == "Sel Plain" }.groupId == home }
            waitGone("selectionBar")
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) { app.vault.entries.value.single { it.title == "Sel Plain" }.groupId == null }
            compose.onNodeWithTag("search").performTextClearance()
        } finally {
            removeGroups("Select work", "Select home")
        }
    }

    @Test
    fun importRowPreviewShowsHistoryAndAsksForThePasswordBeforeShowingSecrets() {
        val id = login("Preview Shop", "me@example.com", "first-preview-Secret")
        val gone = login("Preview Gone", "gone@example.com", "gone-preview-Secret")
        login("Preview Keep", "keep@example.com", "keep-preview-Secret")
        runBlocking {
            app.vault.update(id, listOf(FieldValue("title", "Preview Shop", false), FieldValue("username", "me@example.com", false), FieldValue("password", "second-preview-Secret", true)), null)
        }
        val backupPass = password!!
        val bytes = runBlocking { app.vault.exportBackup(backupPass) }
        writeDownload(PREVIEW_FILE, bytes)
        val preview = runBlocking { app.vault.previewImport(ImportFormat.TESSERA_BACKUP, bytes, backupPass, null) }
        val key = preview.rows.first { it.title == "Preview Shop" }.key
        runBlocking {
            app.vault.update(id, listOf(FieldValue("title", "Preview Shop", false), FieldValue("username", "me@example.com", false), FieldValue("password", "third-preview-Secret", true)), null)
            app.vault.trash(gone)
            app.vault.purge(gone)
        }
        try {
            waitFor("settings")
            compose.onNodeWithTag("settings").performClick()
            waitFor("trashList")
            compose.onNodeWithTag("importBackup").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("sourceTessera")
            compose.onNodeWithTag("sourceTessera").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("importChooseFile")
            compose.onNodeWithTag("importChooseFile").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            pickFile(PREVIEW_FILE)
            waitFor("importPassword")
            compose.onNodeWithTag("importPassword").performTextInput(backupPass)
            compose.onNodeWithTag("importContinue").performClick()
            waitFor("importNext")
            waitFor("importRow:$key")
            val density = compose.activity.resources.displayMetrics.density
            for (section in listOf("updates", "copies", "new")) {
                val toggle = compose.onNodeWithTag("sectionToggle:$section").fetchSemanticsNode().boundsInRoot
                assertTrue("the $section header keeps a 48 dp tap area", toggle.height >= 48f * density)
            }
            compose.onNodeWithTag("importRow:$key").performClick()
            waitFor("importPreview")
            waitForText("Updates “Preview Shop”")
            waitForText("In Tessera")
            waitForText("In the file")
            assertTrue("the password stays hidden in the file column", !shown("second-preview-Secret"))
            assertTrue("the password stays hidden in the Tessera column", !shown("third-preview-Secret"))
            waitForText("History")
            assertTrue("the old password stays hidden in history", !shown("first-preview-Secret"))
            compose.onNodeWithTag("previewShow").performClick()
            waitFor("previewCheckPassword")
            assertTrue("the quick check asks for the master password", shown("Enter the master password"))
            compose.onNodeWithTag("previewCheckPassword").performTextInput("not-the-password")
            compose.onNodeWithTag("previewCheckConfirm").performClick()
            waitFor("previewCheckError")
            assertTrue("a wrong password keeps the secrets hidden", !shown("second-preview-Secret"))
            compose.onNodeWithTag("previewCheckPassword").performTextClearance()
            compose.onNodeWithTag("previewCheckPassword").performTextInput(password!!)
            compose.onNodeWithTag("previewCheckConfirm").performClick()
            compose.waitUntil(10_000) { shown("second-preview-Secret") }
            assertTrue("the Tessera value is shown too", shown("third-preview-Secret"))
            assertTrue("the old history value is shown too", shown("first-preview-Secret"))
            compose.onNodeWithTag("previewBack").performClick()
            waitGone("importPreview")
        } finally {
            runBlocking { app.vault.groups.value.filter { it.name.startsWith("Preview ") }.forEach { runCatching { app.vault.deleteGroup(it.id) } } }
        }
    }

    private fun verify(condition: Boolean, message: String) = assertTrue(message, condition)
}
