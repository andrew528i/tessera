package dev.panzer.tessera

import android.content.ContentValues
import android.content.res.Configuration
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.ImportFormat
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class Wave5MShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val context = instrumentation.context
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val prompts = setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
    private var setup = 0
    private var declined: Set<String> = emptySet()
    private var theme = ThemeMode.SYSTEM

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                val current = app.settings.values.first()
                setup = current.setupSeen
                declined = current.declined
                theme = current.theme
                app.settings.setSetupSeen(SETUP_VERSION)
                app.settings.decline(prompts)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Shots phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password)
                    app.vault.enter()
                }
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(LeavesNoEntries()).around(ServiceOff()).around(unlocked).around(compose)

    private companion object {
        const val PREVIEW_FILE = "wave5m-shots-preview.tessera"
        const val FILES = "com.google.android.documentsui"
    }

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear", timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 20_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun shown(text: String) =
        compose.onAllNodes(hasText(text, substring = true, ignoreCase = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String, millis: Long = 20_000) = compose.waitUntil(millis) { shown(text) }

    private fun hold(tag: String) {
        compose.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("holdMenu", millis = 5_000)
    }

    private fun night(mode: ThemeMode): Boolean =
        (compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            (if (mode == ThemeMode.DARK) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val deadline = System.currentTimeMillis() + 15_000
        while (!night(mode)) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        compose.waitForIdle()
        Thread.sleep(400)
    }

    private fun capture(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(400)
        val language = compose.activity.resources.configuration.locales[0].language
        val root = "/sdcard/Download/wave-5-m-shots/$language"
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    private fun login(title: String, username: String, secret: String, group: String? = null): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(FieldValue("title", title, false), FieldValue("username", username, false), FieldValue("password", secret, true)),
            group,
        )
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

    @Test
    fun captureGroupDeletionSelectionAndImportPreview() {
        runBlocking {
            app.vault.entries.value.forEach { runCatching { app.vault.trash(it.id) } }
            app.vault.trashed().forEach { runCatching { app.vault.purge(it.id) } }
            app.vault.groups.value.filter { it.name in setOf("Finance", "Family") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
        }
        val work = runBlocking { app.vault.createGroup("Finance") }
        val personal = runBlocking { app.vault.createGroup("Family") }
        val shop = login("Shop", "shop@example.com", "shop-first-Secret", work)
        val mail = login("Mail", "mail@example.com", "mail-Secret", personal)
        login("Docs", "keep@example.com", "keep-Secret", work)
        runBlocking { app.vault.update(shop, listOf(FieldValue("title", "Shop", false), FieldValue("username", "shop@example.com", false), FieldValue("password", "shop-second-Secret", true)), work) }
        val backupPass = password
        val bytes = runBlocking { app.vault.exportBackup(backupPass) }
        writeDownload(PREVIEW_FILE, bytes)
        runBlocking {
            app.vault.update(shop, listOf(FieldValue("title", "Shop", false), FieldValue("username", "shop@example.com", false), FieldValue("password", "shop-third-Secret", true)), work)
            app.vault.trash(mail)
            app.vault.purge(mail)
        }
        val preview = runBlocking { app.vault.previewImport(ImportFormat.TESSERA_BACKUP, bytes, backupPass, null) }
        val shopKey = preview.rows.first { it.title == "Shop" }.key
        waitFor("entries")
        waitFor("group:Finance")
        Thread.sleep(700)
        fun shoot() {
            for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                setTheme(mode)
                waitFor("entry:Shop")

                hold("group:Finance")
                compose.onNodeWithTag("groupMenu:delete").performClick()
                waitFor("confirmDeleteGroup")
                waitFor("deleteToTrash")
                compose.waitForIdle()
                Thread.sleep(300)
                capture(folder, "01-group-delete-dialog")
                compose.onNodeWithTag("deleteToTrash").performClick()
                compose.waitForIdle()
                Thread.sleep(300)
                capture(folder, "02-group-delete-trash")
                compose.onNodeWithTag("cancelDeleteGroup").performClick()
                waitGone("confirmDeleteGroup")

                hold("entry:Shop")
                capture(folder, "03-hold-menu-select")
                compose.onNodeWithTag("hold:select").performClick()
                waitFor("selectionBar")
                compose.onNodeWithTag("entry:Docs").performClick()
                compose.waitForIdle()
                Thread.sleep(300)
                waitFor("selectionCount")
                capture(folder, "04-selection-bar")
                compose.onNodeWithTag("selectionMove").performClick()
                waitFor("moveTo:Family")
                capture(folder, "05-move-to-group-picker")
                device.pressBack()
                waitGone("moveTo:Family")
                waitFor("selectionBar")
                compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
                waitGone("selectionBar")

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
                waitFor("importRow:$shopKey")
                capture(folder, "06-import-review")
                compose.onNodeWithTag("importRow:$shopKey").performClick()
                waitFor("importPreview")
                waitFor("previewCompare")
                capture(folder, "07-import-row-preview")
                compose.onNodeWithTag("previewShow").performClick()
                waitFor("previewCheckPassword")
                capture(folder, "08-import-preview-quick-check")
                compose.onNodeWithTag("previewCheckPassword").performTextInput(password)
                compose.onNodeWithTag("previewCheckConfirm").performClick()
                compose.waitUntil(10_000) { shown("shop-second-Secret") }
                capture(folder, "09-import-preview-revealed")
                compose.onNodeWithTag("previewBack").performClick()
                waitGone("importPreview")
                repeat(4) {
                    if (compose.exists("importBack")) {
                        compose.onNodeWithTag("importBack").performClick()
                        Thread.sleep(300)
                    }
                }
                waitFor("trashList")
                device.pressBack()
                waitFor("entries")
            }
        }
        try {
            shoot()
            shell("cmd locale set-app-locales dev.panzer.tessera.debug --locales ru")
            Thread.sleep(1200)
            waitFor("entries")
            shoot()
        } finally {
            shell("cmd locale set-app-locales dev.panzer.tessera.debug --locales \"\"")
            runBlocking {
                app.vault.groups.value.filter { it.name in setOf("Finance", "Family") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            }
        }
    }

    @After
    fun leaveClean() {
        runBlocking {
            runCatching { app.settings.setTheme(theme) }
            runCatching { app.settings.setSetupSeen(setup) }
            runCatching {
                app.settings.forgetDeclined(prompts)
                app.settings.decline(declined)
            }
        }
        shell("content delete --uri content://media/external/downloads --where _display_name='$PREVIEW_FILE'")
        shell("find /sdcard/Download -name '$PREVIEW_FILE' -delete")
    }
}
