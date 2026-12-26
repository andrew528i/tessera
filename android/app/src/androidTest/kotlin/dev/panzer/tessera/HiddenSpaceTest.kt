package dev.panzer.tessera

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.pm.ApplicationInfo
import android.view.WindowManager
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import androidx.work.WorkManager
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.GeneratedPasswords
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.Vault
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Target as PeerTarget
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException

@RunWith(AndroidJUnit4::class)
class HiddenSpaceTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val ordinary = "correct horse battery"
    private val hidden = "quiet hidden battery"

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun type(tag: String, text: String) {
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(text)
    }

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun setupAutofill() {
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    private fun showMain() {
        shell("am start -W -n ${app.packageName}/dev.panzer.tessera.ui.MainActivity")
        device.waitForIdle()
    }

    private fun form() {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields username,password")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open")
    }

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected")
    }

    private fun unlockUi(password: String, hiddenSpace: Boolean) {
        waitFor("password")
        type("password", password)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entries")
        assertEquals(hiddenSpace, app.vault.hiddenInfo.value != null)
        assertEquals(hiddenSpace, app.vault.isHidden())
    }

    private fun fresh(password: String) {
        shell("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        shell("pm grant ${app.packageName} android.permission.ACCESS_LOCAL_NETWORK")
        shell("pm grant ${app.packageName} android.permission.RECEIVE_SMS")
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) return@runBlocking
            if (app.vault.stage.value != Stage.Unlocked) app.vault.unlock(password)
            app.vault.enter()
            app.vault.reset(password)
        }
        waitFor("createVault")
    }

    private fun leaveFresh(password: String) {
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) return@runBlocking
            if (app.vault.stage.value != Stage.Unlocked) app.vault.unlock(password)
            app.vault.enter()
            app.vault.reset(password)
        }
    }

    private fun createFromUi(password: String, hiddenPassword: String?) {
        waitFor("createVault")
        runBlocking { app.settings.setSetupSeen(0) }
        compose.onNodeWithTag("createVault").performClick()
        waitFor("newPassword")
        type("newPassword", password)
        type("repeatPassword", password)
        compose.onNodeWithTag("create").assertIsEnabled()
        if (hiddenPassword != null) {
            compose.onNodeWithTag("hiddenToggle").performScrollTo().performClick()
            waitFor("hiddenPassword")
            type("hiddenPassword", hiddenPassword)
            type("hiddenRepeat", hiddenPassword)
        }
        compose.onNodeWithTag("create").assertIsEnabled().performScrollTo().performClick()
        waitFor("nextSteps")
        compose.onNodeWithTag("nextStepsHide").performClick()
        waitFor("entries")
    }

    private fun textFiles(): List<File> {
        val roots = listOfNotNull(app.filesDir, app.cacheDir, app.noBackupFilesDir, app.getExternalFilesDir(null), app.filesDir.parentFile?.let { File(it, "shared_prefs") })
        return roots.flatMap { root -> root.walkTopDown().filter { it.isFile }.toList() }
    }

    private fun contains(file: File, marker: String): Boolean = runCatching { file.readBytes().toString(Charsets.ISO_8859_1).contains(marker) }.getOrDefault(false)

    @After
    fun clean() {
        runCatching { instrumentation.runOnMainSync { app.vault.lock() } }
        RecentLogins.forget(Target(null, target))
        runCatching { shell("settings delete secure autofill_service") }
        runCatching { shell("ime set com.google.android.inputmethod.latin/com.android.inputmethod.latin.LatinIME") }
    }

    @Test
    fun createsAtSetupUnlocksEachSpaceOnlyAndLeavesNoTrace() {
        assumeTrue("needs a freshly installed app, run make check", arguments.getString("fresh") != null)
        fresh(ordinary)
        runBlocking { app.settings.setSetupSeen(0) }
        compose.onNodeWithTag("createVault").performClick()
        waitFor("newPassword")
        type("newPassword", ordinary)
        type("repeatPassword", ordinary)
        compose.onNodeWithTag("hiddenToggle").performScrollTo().performClick()
        waitFor("hiddenPassword")
        type("hiddenPassword", ordinary)
        type("hiddenRepeat", ordinary)
        compose.onNodeWithTag("create").performScrollTo().performClick()
        waitFor("hiddenPassword:problem")
        assertEquals("the same password twice makes no vault", Stage.Unpaired, app.vault.stage.value)
        type("hiddenPassword", hidden)
        type("hiddenRepeat", hidden)
        compose.onNodeWithTag("create").assertIsEnabled().performScrollTo().performClick()
        waitFor("nextSteps")
        compose.onNodeWithTag("nextStepsHide").performClick()
        waitFor("entries")

        val hiddenTitle = "hidden-audit-title-73"
        val hiddenDomain = "hidden-audit.example"
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        unlockUi(hidden, hiddenSpace = true)
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", hiddenTitle, false),
                    FieldValue("username", "hidden-user-73", false),
                    FieldValue("password", "hidden-pass-73", true),
                    FieldValue("urls", "https://$hiddenDomain", false),
                ),
                null,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Hidden autofill login", false),
                    FieldValue("username", "hiddenuser", false),
                    FieldValue("password", "hiddenpass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        waitFor("entry:$hiddenTitle")

        val secureBefore = runBlocking { app.settings.values.first().secureScreen }
        runBlocking { app.settings.setSecureScreen(false) }
        compose.waitUntil(5_000) { app.vault.hiddenInfo.value != null }
        val flags = compose.activity.window.attributes.flags
        assertTrue("FLAG_SECURE stays on while the hidden space is open", flags and WindowManager.LayoutParams.FLAG_SECURE != 0)
        runBlocking { app.settings.setSecureScreen(secureBefore) }

        setupAutofill()
        form()
        field("Username").click()
        pick("Hidden autofill login").click()
        filled("hiddenuser/hiddenpass//")
        device.pressBack()
        device.pressBack()
        showMain()

        val biometricError = assertThrows(Exception::class.java) { runBlocking { app.vault.keySecret() } }
        assertTrue("a hidden space keeps biometrics for the ordinary space only: $biometricError", biometricError.toString().contains("Biometrics open only the ordinary space"))

        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        assertNull(app.vault.hiddenInfo.value)
        unlockUi(ordinary, hiddenSpace = false)
        compose.onNodeWithTag("entry:$hiddenTitle").assertDoesNotExist()
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Ordinary autofill login", false),
                    FieldValue("username", "ordinaryuser", false),
                    FieldValue("password", "ordinarypass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
            assertTrue("ordinary space has a biometric secret", app.vault.keySecret().isNotEmpty())
        }
        form()
        field("Username").click()
        assertNotNull("only the ordinary login is offered", device.wait(Until.findObject(By.text("Ordinary autofill login")), 10_000))
        assertFalse("the hidden login is not offered in the ordinary space", device.hasObject(By.text("Hidden autofill login")))
        pick("Ordinary autofill login").click()
        filled("ordinaryuser/ordinarypass//")
        device.pressBack()
        device.pressBack()
        showMain()

        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        unlockUi(hidden, hiddenSpace = true)
        form()
        field("Username").click()
        assertNotNull("the hidden login is offered in the hidden space", device.wait(Until.findObject(By.text("Hidden autofill login")), 10_000))
        assertFalse("the ordinary login is not offered in the hidden space", device.hasObject(By.text("Ordinary autofill login")))
        device.pressBack()
        device.pressBack()
        showMain()
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")

        val hiddenLockedTitle = "hidden-locked-title-73"
        val hiddenLockedUser = "hidden-locked-user-73"
        val hiddenLockedPass = "hidden-locked-pass-73"
        val hiddenLockedDomain = "hidden-locked.example"
        runBlocking {
            app.vault.saveLocked(
                hiddenLockedDomain,
                null,
                hiddenLockedTitle,
                hiddenLockedUser,
                hiddenLockedPass,
                "https://$hiddenLockedDomain",
                null,
            )
            assertEquals("the vault stays locked after a hidden locked save", Stage.Locked, app.vault.stage.value)
            assertTrue("a hidden locked save keeps no local draft", app.locked.load().isEmpty())
            app.vault.unlock(ordinary)
            app.vault.enter()
            assertTrue("the ordinary space never sees the hidden locked save", app.vault.entries.value.none { it.title == hiddenLockedTitle })
            assertTrue(app.vault.entries.value.none { it.username == hiddenLockedUser })
            app.vault.lock()
            app.vault.unlock(hidden)
            app.vault.enter()
            assertTrue("the hidden space applies its locked save", app.vault.entries.value.any { it.title == hiddenLockedTitle })
            assertTrue(app.vault.applyPending(notify = false) == 0)
            app.vault.lock()
        }
        waitFor("password")

        fun journalOf(open: String): List<String> {
            val before = journalMark()
            runBlocking {
                app.vault.unlock(open)
                app.vault.enter()
                runCatching { app.vault.syncNow() }
                Diagnostics.log("vault", "a line about the open space")
                app.vault.lock()
                app.vault.saveLocked("journal.example", null, "Journal", "journal-user", "journal-pass", "https://journal.example", null)
                app.vault.unlock(open)
                app.vault.enter()
                app.vault.applyPending(notify = false)
                app.vault.lock()
            }
            return journalSince(before, keepSync = true)
        }
        val plainJournal = journalOf(ordinary)
        val hiddenJournal = journalOf(hidden)
        assertTrue("an ordinary session writes lines about its content: $plainJournal", plainJournal.any { !spaceIndependent(it) })
        assertTrue("a hidden session adds only space-independent lines: $hiddenJournal", hiddenJournal.all(::spaceIndependent))
        assertTrue("a hidden session keeps its sync line, so the journal has no gap: $hiddenJournal", hiddenJournal.any { it.startsWith("sync ") })
        fun journalAfterLockedSave(last: String, discard: Boolean): List<String> {
            runBlocking {
                app.vault.unlock(last)
                app.vault.enter()
                app.vault.lock()
            }
            val before = journalMark()
            runBlocking {
                val record = app.vault.saveLocked("mixed.example", null, "Mixed", "mixed-user", "mixed-pass", "https://mixed.example", null)
                if (discard) app.vault.discardLocked(record)
                app.vault.unlock(ordinary)
                app.vault.enter()
                app.vault.applyPending(notify = false)
                app.vault.lock()
            }
            return journalSince(before)
        }
        assertEquals(
            "a hidden locked save followed by an ordinary unlock reads like an ordinary save that was undone",
            journalAfterLockedSave(ordinary, discard = true),
            journalAfterLockedSave(hidden, discard = false),
        )
        waitFor("password")

        assertTrue(app.applicationInfo.flags and ApplicationInfo.FLAG_ALLOW_BACKUP == 0)
        val files = textFiles()
        for (file in files) {
            for (marker in listOf(hiddenTitle, hiddenDomain, hidden, hiddenLockedTitle, hiddenLockedDomain, hiddenLockedUser, hiddenLockedPass)) {
                assertFalse("${file.path} mentions a hidden value", contains(file, marker))
            }
        }
        assertFalse("no website icon is cached for a hidden site", File(File(app.cacheDir, "website-icons"), "$hiddenDomain.png").exists())
        val journal = Diagnostics.records().joinToString("\n") { "${it.area} ${it.message}" }
        for (marker in listOf(hiddenTitle, hiddenDomain, hidden, hiddenLockedTitle, hiddenLockedDomain, hiddenLockedUser, hiddenLockedPass)) {
            assertFalse("the diagnostics journal mentions a hidden value: $journal", journal.contains(marker))
        }
        assertFalse("the diagnostics journal mentions the hidden space: $journal", journal.lowercase().contains("hidden space"))
        leaveFresh(ordinary)
    }

    private fun journalMark(): String {
        val mark = "mark ${System.nanoTime()}"
        Diagnostics.log("test", mark)
        compose.waitUntil(5_000) { Diagnostics.records().any { it.area == "test" && it.message == mark } }
        return mark
    }

    private fun spaceIndependent(line: String) =
        line.startsWith("sync ") || line in listOf("vault the fill session ended", "vault the idle time ended", "vault locked by the setting")

    private fun journalSince(mark: String, keepSync: Boolean = false): List<String> {
        val end = journalMark()
        return Diagnostics.records()
            .dropWhile { it.message != end }
            .drop(1)
            .takeWhile { it.message != mark }
            .filter { (keepSync || it.area != "sync") && it.area != "background" && it.area != "nearby" }
            .map { "${it.area} ${it.message}" }
            .reversed()
    }

    private fun clipIsSensitive(): Boolean {
        var sensitive = false
        instrumentation.uiAutomation.adoptShellPermissionIdentity("android.permission.READ_CLIPBOARD_IN_BACKGROUND")
        try {
            instrumentation.runOnMainSync {
                val description = app.getSystemService(ClipboardManager::class.java).primaryClipDescription
                sensitive = description?.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) == true
            }
        } finally {
            instrumentation.uiAutomation.dropShellPermissionIdentity()
        }
        return sensitive
    }

    private fun clearingScheduled(): Boolean =
        WorkManager.getInstance(app).getWorkInfosForUniqueWork(Clipboard.CLEARING).get().any { !it.state.isFinished }

    private fun login(title: String, username: String, password: String) = listOf(
        FieldValue("title", title, false),
        FieldValue("username", username, false),
        FieldValue("password", password, true),
        FieldValue("urls", "androidapp://$target", false),
    )

    @Test
    fun aHiddenSessionLeavesNothingForTheLockedPhone() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        val ordinaryTitle = "ordinary-locked-index-73"
        val hiddenTitle = "hidden-locked-index-73"
        runBlocking {
            app.vault.create(Kind.LOGIN, login(ordinaryTitle, "ordinaryuser", "ordinarypass"), null)
            app.vault.keepGenerated("ordinary-generated-73", "ordinary-generated.example", null, null)
            app.vault.lock()
            app.vault.unlock(hidden)
            app.vault.enter()
            app.vault.create(Kind.LOGIN, login(hiddenTitle, "hiddenuser", "hiddenpass"), null)
            app.vault.keepGenerated("hidden-generated-73", "hidden-generated.example", null, null)
            assertTrue("the hidden space lists its own generated password", app.generated.load().any { it.password == "hidden-generated-73" })
        }
        WorkManager.getInstance(app).cancelUniqueWork(Clipboard.CLEARING).result.get()
        instrumentation.runOnMainSync { Clipboard.copy(app, "hiddenuser", sensitive = false) }
        assertTrue("every copy in a hidden space is marked sensitive like in the ordinary space", clipIsSensitive())
        assertFalse("a plain copy in a hidden space is kept like in the ordinary space, so clearing tells nothing", clearingScheduled())
        runBlocking { app.vault.lock() }

        val indexed = app.index.load().map { it.title }
        assertTrue("the locked autofill index keeps the ordinary entries: $indexed", ordinaryTitle in indexed)
        assertFalse("the locked autofill index holds no hidden title: $indexed", hiddenTitle in indexed)
        val stored = GeneratedPasswords(app).load().map { it.password }
        assertTrue("the generated-password file keeps the ordinary history", "ordinary-generated-73" in stored)
        assertFalse("the generated-password file never holds a hidden generated password", "hidden-generated-73" in stored)
        assertTrue("a locked phone keeps no hidden generated password in memory", app.generated.load().none { it.password == "hidden-generated-73" })

        setupAutofill()
        form()
        field("Username").click()
        assertNotNull("a locked fill offers the ordinary login", device.wait(Until.findObject(By.text(ordinaryTitle)), 10_000))
        assertFalse("a locked fill after a hidden session offers no hidden title", device.hasObject(By.text(hiddenTitle)))
        device.pressBack()
        device.pressBack()
        showMain()

        runBlocking {
            app.vault.keepGenerated("locked-generated-73", "locked-generated.example", null, null)
            assertFalse("a password generated while locked after a hidden session stays off the disk", GeneratedPasswords(app).load().any { it.password == "locked-generated-73" })
            app.vault.unlock(ordinary)
            app.vault.enter()
            val ordinaryGenerated = app.generated.load().map { it.password }
            assertTrue("the ordinary space keeps its generated password", "ordinary-generated-73" in ordinaryGenerated)
            assertFalse("no hidden generated password reaches the ordinary space: $ordinaryGenerated", "hidden-generated-73" in ordinaryGenerated || "locked-generated-73" in ordinaryGenerated)
        }
        leaveFresh(ordinary)
    }

    private fun keepHeld(title: String) {
        waitFor("heldSave")
        compose.onNodeWithText(app.getString(R.string.held_question, title)).assertExists()
        compose.onNodeWithTag("heldKeep").performClick()
        compose.waitUntil(15_000) { app.vault.held.value.none { it.title == title } && heldUsers() > 0 }
    }

    private fun heldUsers(): Int = app.vault.entries.value.count { it.username == "held-user" }

    private fun open(password: String) {
        waitFor("password")
        type("password", password)
        compose.onNodeWithTag("password").performImeAction()
        compose.waitUntil(60_000) { compose.exists("search") || compose.exists("edit:title") }
    }

    private fun editorOpens(): Boolean = runCatching { compose.waitUntil(3_000) { compose.exists("edit:title") } }.isSuccess

    private fun startLogin(title: String) {
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        type("edit:title", title)
    }

    @Test
    fun whatWasTypedInOneSpaceComesBackOnlyThere() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        compose.onNodeWithTag("lock").performClick()
        open(hidden)
        compose.onNodeWithTag("search").performTextInput("quiet-search-73")
        startLogin("quiet-draft-73")
        compose.runOnUiThread { app.vault.lock() }

        open(ordinary)
        assertFalse("the ordinary space opens no editor of the hidden one", editorOpens())
        assertEquals("the ordinary space shows no search of the hidden one", "", app.filters.query.value)
        compose.onNodeWithTag("search").performTextInput("plain-search-73")
        startLogin("plain-draft-73")
        compose.runOnUiThread { app.vault.lock() }

        open(hidden)
        waitFor("edit:title")
        compose.onNodeWithTag("edit:title").assertTextContains("quiet-draft-73")
        assertEquals("the hidden space shows no search of the ordinary one", "", app.filters.query.value)
        compose.runOnUiThread { app.vault.lock() }

        open(ordinary)
        waitFor("edit:title")
        compose.onNodeWithTag("edit:title").assertTextContains("plain-draft-73")
        leaveFresh(ordinary)
    }

    @Test
    fun aHiddenSpaceLeavesNoOpenScreenNoticeOrLoginBehind() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        runBlocking { app.settings.setSaveGroup("a-group-of-another-space") }
        compose.onNodeWithTag("lock").performClick()
        unlockUi(hidden, hiddenSpace = true)
        val id = runBlocking { app.vault.create(Kind.LOGIN, login("quiet-entry-73", "quietuser", "quietpass"), null) }
        waitFor("entry:quiet-entry-73")
        startLogin("quiet-draft-74")

        compose.runOnUiThread { app.scope.launch { app.vault.unlock(ordinary) } }
        compose.waitUntil(60_000) { !app.vault.isHidden() }
        val left = runCatching { compose.waitUntil(10_000) { compose.exists("search") && !compose.exists("edit:title") } }.isSuccess
        assertTrue("an editor of the hidden space does not stay on the screen when another space opens", left)
        assertEquals("a group that is not here is not kept as the place for saves", "", runBlocking { app.settings.values.first().saveGroup })
        TesseraAutofillService.rememberLogin(app.vault, Target(null, target), id)
        assertEquals("a login filled from the hidden space is not remembered here", null, RecentLogins.recall(Target(null, target)))
        leaveFresh(ordinary)
    }

    @Test
    fun aLockedSaveAfterARestartAsksInWhicheverSpaceOpens() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        val restarted = Vault(app, app.settings, app.index, app.generated, app.locked)
        runBlocking {
            restarted.saveLocked("held-ordinary.example", null, "Held ordinary", "held-user", "held-pass-1", "https://held-ordinary.example", null)
            restarted.saveLocked("held-hidden.example", null, "Held hidden", "held-user", "held-pass-2", "https://held-hidden.example", null)
            val discarded = restarted.saveLocked("held-undone.example", null, "Held undone", "held-user", "held-pass-3", "https://held-undone.example", null)
            restarted.discardLocked(discarded)
        }
        assertEquals("a save made while the last space is unknown is held on the phone", listOf("Held ordinary", "Held hidden"), app.locked.load().filter { it.held }.map { it.title })

        unlockUi(ordinary, hiddenSpace = false)
        assertEquals("a held save is never applied without asking", 0, heldUsers())
        keepHeld("Held ordinary")
        waitFor("heldSave")
        compose.onNodeWithText(app.getString(R.string.held_question, "Held hidden")).assertExists()
        assertEquals("the kept save is in the ordinary space", 1, heldUsers())
        runBlocking { app.vault.lock() }
        waitFor("password")

        unlockUi(hidden, hiddenSpace = true)
        assertEquals(0, heldUsers())
        keepHeld("Held hidden")
        assertEquals("the hidden space asks the same question and keeps the save", 1, heldUsers())
        assertTrue("a held save is never kept on the phone once it is decided", app.locked.load().isEmpty())
        runBlocking {
            app.vault.lock()
            app.vault.unlock(ordinary)
            app.vault.enter()
        }
        assertTrue("nothing is held any more", app.vault.held.value.isEmpty())
        assertEquals("the save kept in the hidden space never reaches the ordinary space", 1, heldUsers())
        leaveFresh(ordinary)
    }

    @Test
    fun insideAHiddenSpacePasswordChecksUseItsOwnPassword() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        unlockUi(hidden, hiddenSpace = true)
        runBlocking {
            app.vault.checkPassword(hidden)
            val wrong = runCatching { app.vault.checkPassword(ordinary) }.exceptionOrNull()
            assertTrue("the master password does not confirm a hidden session: $wrong", wrong is TesseraException.WrongPassword)
            val invite = runCatching { app.vault.invite(Addresses.wifi(app) ?: "127.0.0.1", null) }.exceptionOrNull()
            assertEquals("a hidden space refuses to add a device", app.getString(R.string.core_add_device_ordinary), invite?.let { describe(app, it) })
        }
        compose.onNodeWithTag("settings").performClick()
        waitFor("changePassword")
        compose.onNodeWithText(app.getString(R.string.settings_change_password_ordinary)).assertExists()
        compose.onNodeWithTag("changePassword").performScrollTo().performClick()
        compose.waitForIdle()
        assertFalse("changing the master password does not open inside a hidden space", compose.exists("currentPassword"))
        systemBack()
        leaveFresh(ordinary)
    }

    private fun openHiddenSpaces() {
        compose.waitForIdle()
        compose.onNodeWithTag("settings").performClick()
        waitFor("settingsTitle")
        compose.waitForIdle()
        compose.onNodeWithTag("settingsTitle").performTouchInput { longClick() }
        waitFor("hiddenIntro")
    }

    private fun systemBack() {
        compose.waitForIdle()
        compose.activity.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    private fun leaveHiddenSpaces() {
        waitFor("hiddenIntro")
        systemBack()
        waitFor("settingsTitle")
        systemBack()
        waitFor("entries")
    }

    private fun containsText(fragment: String) =
        compose.onAllNodes(hasText(fragment, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun syncLoggedAfter(since: Long) {
        try {
            compose.waitUntil(20_000) {
                Diagnostics.records().any { it.area == "sync" && it.millis.toLong() >= since && it.message.startsWith("with ") }
            }
        } catch (timeout: ComposeTimeoutException) {
            val lines = Diagnostics.records().filter { it.area == "sync" && it.millis.toLong() >= since }.joinToString("\n") { "${it.millis} ${it.message}" }
            throw AssertionError("no successful sync after deleting, sync entries since $since:\n$lines", timeout)
        }
    }

    private fun withSpare(password: String, block: (Tessera) -> Unit) {
        val host = Addresses.wifi(instrumentation.targetContext) ?: "127.0.0.1"
        val directory = File(app.cacheDir, "spare-phone").apply { deleteRecursively() }
        val spare = Tessera(directory.path)
        try {
            runBlocking {
                val invite = app.vault.invite(host, "Spare phone")
                val phone = app.vault.devices().single { it.`this` }
                val inviter = spare.inviteHost(invite.link)
                val target = PeerTarget(phone.fingerprint, phone.name, Addresses.resolve(inviter.address)!!)
                spare.pair(invite.link, "Spare 11", target.address)
                spare.unlock(password)
                spare.serve(host)
                spare.sync(listOf(target))
                app.vault.syncNow()
            }
            block(spare)
        } finally {
            runCatching { spare.stopServing() }
            runCatching { spare.lock() }
            runBlocking { runCatching { app.vault.stopServing() } }
            directory.deleteRecursively()
        }
    }

    private fun waitForMessage(fragment: String) {
        try {
            compose.waitUntil(30_000) {
                compose.onAllNodes(hasText(fragment, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$fragment\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun createdMessage() {
        waitForMessage("Hidden space created")
        compose.waitUntil(15_000) {
            compose.onAllNodes(hasText("Hidden space created", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isEmpty()
        }
    }

    @Test
    fun createsLaterOnTheCalmScreenWithoutTheMasterPassword() {
        fresh(ordinary)
        createFromUi(ordinary, null)
        val laterHidden = "later hidden battery"

        openHiddenSpaces()
        waitFor("hiddenCreate")
        assertTrue("the intro promises only what the docs say", containsText("points to them"))
        assertFalse("the intro makes no absolute promise", containsText("shows that they exist"))
        compose.onNodeWithTag("hiddenCreate").assertIsNotEnabled()
        assertFalse("no reason before the user interacts", compose.exists("hiddenCreateReason"))
        assertFalse("no reason before the user interacts", compose.exists("hiddenRepeatReason"))
        compose.onNodeWithTag("hiddenDelete").performScrollTo().assertIsNotEnabled()
        assertFalse("no reason before the user interacts", compose.exists("hiddenDeleteReason"))
        compose.onNodeWithTag("hiddenDeletePassword").performScrollTo().performImeAction()
        waitFor("hiddenDeleteReason")
        compose.onNodeWithTag("hiddenDeleteReason").assertTextEquals("Enter the hidden space password")
        compose.onNodeWithTag("hiddenNewPassword").performTextInput("short")
        waitFor("hiddenCreateReason")
        compose.onNodeWithTag("hiddenCreateReason").assertTextEquals("At least 8 characters")
        compose.onNodeWithTag("hiddenCreate").assertIsNotEnabled()
        type("hiddenNewPassword", "🔐🔐🔐🔐")
        type("hiddenRepeat", "🔐🔐🔐🔐")
        waitFor("hiddenCreateReason")
        compose.onNodeWithTag("hiddenCreateReason").assertTextEquals("At least 8 characters")
        compose.onNodeWithTag("hiddenCreate").assertIsNotEnabled()
        compose.onNodeWithTag("hiddenRepeat").performScrollTo().performTextClearance()
        type("hiddenNewPassword", laterHidden)
        waitFor("hiddenRepeatReason")
        compose.onNodeWithTag("hiddenRepeatReason").assertTextEquals("Repeat the hidden password")
        compose.onNodeWithTag("hiddenCreate").assertIsNotEnabled()
        type("hiddenRepeat", "something else")
        waitFor("hiddenRepeatReason")
        compose.onNodeWithTag("hiddenRepeatReason").assertTextEquals("The two passwords differ")
        compose.onNodeWithTag("hiddenCreate").assertIsNotEnabled()
        type("hiddenRepeat", laterHidden)
        compose.onNodeWithTag("hiddenCreateReason").assertDoesNotExist()
        compose.onNodeWithTag("hiddenRepeatReason").assertDoesNotExist()
        compose.onNodeWithTag("hiddenCreate").assertIsEnabled().performClick()
        createdMessage()
        leaveHiddenSpaces()

        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        unlockUi(laterHidden, hiddenSpace = true)
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        unlockUi(ordinary, hiddenSpace = false)
        leaveFresh(ordinary)
    }

    @Test
    fun deletesTheOpenHiddenSpaceWithConfirmationAndReturnsToUnlock() {
        fresh(ordinary)
        createFromUi(ordinary, hidden)
        withSpare(ordinary) { spare ->
            runBlocking {
                spare.unlock(hidden)
                assertTrue("the spare opens the hidden space before the delete", spare.isHidden())
                spare.lock()
            }
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(hidden, hiddenSpace = true)
            openHiddenSpaces()
            waitFor("hiddenDelete")
            assertFalse("no create form inside a hidden space", compose.exists("hiddenNewPassword"))
            assertFalse("no create form inside a hidden space", compose.exists("hiddenDeleteReason"))
            compose.onNodeWithTag("hiddenDeletePassword").performScrollTo().performTextInput("wrong hidden battery")
            compose.onNodeWithTag("hiddenDelete").performScrollTo().performClick()
            waitFor("hiddenDeleteConfirm")
            compose.onNodeWithTag("hiddenDeleteConfirm").performClick()
            waitFor("hiddenDeleteError")
            compose.onNodeWithTag("hiddenDeleteError").assertTextEquals("Wrong password")
            type("hiddenDeletePassword", hidden)
            compose.onNodeWithTag("hiddenDelete").performScrollTo().performClick()
            waitFor("hiddenDeleteConfirm")
            assertFalse("the confirmation does not promise forever", containsText("Delete forever"))
            compose.onNodeWithTag("hiddenDeleteConfirm").assertIsEnabled()
            val beforeDelete = System.currentTimeMillis() - 1
            compose.onNodeWithTag("hiddenDeleteConfirm").performClick()
            waitFor("password")
            assertEquals(Stage.Locked, app.vault.stage.value)
            assertFalse("the deleted space is not remembered as hidden", app.vault.isHiddenLastSpace())
            syncLoggedAfter(beforeDelete)
            runBlocking {
                assertThrows(TesseraException.WrongPassword::class.java) { spare.unlock(hidden) }
            }
            compose.onNodeWithTag("password").performTextInput(hidden)
            compose.onNodeWithTag("password").performImeAction()
            waitFor("unlockError")
            type("password", ordinary)
            compose.onNodeWithTag("password").performImeAction()
            waitFor("entries")
            assertEquals(Stage.Unlocked, app.vault.stage.value)
            assertFalse(app.vault.isHidden())
        }
        leaveFresh(ordinary)
    }

    @Test
    fun severalHiddenSpacesAndDeletingOneFromTheCalmScreen() {
        fresh(ordinary)
        createFromUi(ordinary, null)
        val first = "first hidden battery"
        val second = "second hidden battery"

        withSpare(ordinary) {
            openHiddenSpaces()
            type("hiddenNewPassword", first)
            type("hiddenRepeat", first)
            compose.onNodeWithTag("hiddenCreate").assertIsEnabled().performClick()
            createdMessage()
            type("hiddenNewPassword", second)
            type("hiddenRepeat", second)
            compose.onNodeWithTag("hiddenCreate").assertIsEnabled().performClick()
            createdMessage()
            leaveHiddenSpaces()

            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(first, hiddenSpace = true)
            runBlocking {
                app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "First only", false), FieldValue("username", "one", false)), null)
            }
            waitFor("entry:First only")
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(second, hiddenSpace = true)
            assertTrue("the second space starts empty", app.vault.entries.value.isEmpty())
            runBlocking {
                app.vault.create(Kind.LOGIN, listOf(FieldValue("title", "Second only", false), FieldValue("username", "two", false)), null)
            }
            waitFor("entry:Second only")
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(first, hiddenSpace = true)
            assertTrue(app.vault.entries.value.any { it.title == "First only" })
            assertTrue("one space never shows another", app.vault.entries.value.none { it.title == "Second only" })
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(ordinary, hiddenSpace = false)

            openHiddenSpaces()
            waitFor("hiddenDelete")
            compose.onNodeWithTag("hiddenDelete").assertIsNotEnabled()
            assertFalse("no reason before the user interacts", compose.exists("hiddenDeleteReason"))
            val deleteField = compose.onNodeWithTag("hiddenDeletePassword")
            deleteField.performScrollTo().performTextInput("x")
            deleteField.performTextClearance()
            waitFor("hiddenDeleteReason")
            compose.onNodeWithTag("hiddenDeleteReason").assertTextEquals("Enter the hidden space password")
            compose.onNodeWithTag("hiddenDelete").assertIsNotEnabled()
            compose.onNodeWithTag("hiddenDeletePassword").performTextInput("wrong hidden battery")
            compose.onNodeWithTag("hiddenDelete").performScrollTo().assertIsEnabled().performClick()
            waitFor("hiddenDeleteConfirm")
            compose.onNodeWithTag("hiddenDeleteConfirm").performClick()
            waitFor("hiddenDeleteError")
            compose.onNodeWithTag("hiddenDeleteError").assertIsDisplayed().assertTextEquals("Wrong password")
            type("hiddenDeletePassword", first)
            compose.onNodeWithTag("hiddenDelete").performScrollTo().performClick()
            waitFor("hiddenDeleteConfirm")
            assertTrue("the confirmation says what happens on other devices", containsText("Other devices delete it when they next sync"))
            assertTrue("the confirmation says old copies still open", containsText("can still open it with its password"))
            assertFalse("the confirmation has no internal words", containsText("rows"))
            assertFalse("the confirmation does not promise forever", containsText("Delete forever"))
            val beforeDelete = System.currentTimeMillis() - 1
            compose.onNodeWithTag("hiddenDeleteConfirm").performClick()
            compose.waitUntil(30_000) { !compose.exists("hiddenDeleteConfirm") }
            waitForMessage("Hidden space deleted")
            syncLoggedAfter(beforeDelete)
            leaveHiddenSpaces()

            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            unlockUi(second, hiddenSpace = true)
            assertTrue("the other hidden space is untouched", app.vault.entries.value.any { it.title == "Second only" })
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            compose.onNodeWithTag("password").performTextInput(first)
            compose.onNodeWithTag("password").performImeAction()
            waitFor("unlockError")
            assertFalse("the deleted hidden password opens nothing", (app.vault.stage.value == Stage.Unlocked))
            type("password", ordinary)
            compose.onNodeWithTag("password").performImeAction()
            waitFor("entries")
            assertFalse(app.vault.isHidden())
        }
        leaveFresh(ordinary)
    }

    @Test
    fun deleteConfirmationScrollsWithoutClippingAtLargeFontOnASmallPhone() {
        fresh(ordinary)
        createFromUi(ordinary, null)
        try {
            shell("wm size 720x1280")
            shell("settings put system font_scale 2.0")
            Thread.sleep(2_000)
            showMain()
            waitFor("entries")
            openHiddenSpaces()
            waitFor("hiddenDelete")
            type("hiddenDeletePassword", "x")
            compose.onNodeWithTag("hiddenDelete").performScrollTo().performClick()
            waitFor("hiddenDeleteBody")
            val body = compose.onNodeWithTag("hiddenDeleteBody").fetchSemanticsNode()
            assertTrue("the whole confirmation text is laid out, not clipped to a line: ${body.size.height}", body.size.height > 300)
            compose.onNodeWithTag("hiddenDeleteConfirm").performScrollTo().assertIsDisplayed().assertIsEnabled()
        } finally {
            runCatching { shell("wm size reset") }
            runCatching { shell("settings put system font_scale 1.0") }
            Thread.sleep(1_500)
            runCatching { leaveFresh(ordinary) }
        }
    }
}
