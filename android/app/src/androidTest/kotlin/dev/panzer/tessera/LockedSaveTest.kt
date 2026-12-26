package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class LockedSaveTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val target = InstrumentationRegistry.getInstrumentation().context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun form(fields: String = "username,password", next: String? = null) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n ${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields $fields" + (next?.let { " --es next $it" } ?: ""))
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun type(hint: String, text: String) {
        field(hint).click()
        if (device.wait(Until.hasObject(By.text("Pick another login")), 1_500)) device.pressBack()
        shell("input text $text")
        waitFor("the \"$hint\" field holds \"$text\"") {
            val shown = runCatching { device.findObject(By.hint(hint))?.text }.getOrNull()
            shown == text || runCatching { device.findObject(By.textStartsWith("filled:"))?.text }.getOrNull()?.contains(text) == true
        }
    }

    private fun submit() {
        pick("Sign in").click()
        device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click() ?: error("the save prompt did not appear")
    }

    private fun confirmation() {
        val change = app.getString(R.string.autofill_change)
        val undo = app.getString(R.string.autofill_undo)
        val deadline = System.currentTimeMillis() + 15_000
        while (device.findObject(By.text(change).pkg(app.packageName)) == null || device.findObject(By.text(undo).pkg(app.packageName)) == null) {
            assertTrue("the saved confirmation did not appear, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() }, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun sheet(): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            device.findObject(By.text("Save").pkg(app.packageName))?.let { return it }
            device.findObject(By.text("Update").pkg(app.packageName))?.let { return it }
            assertTrue("the Tessera save confirmation did not appear, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() }, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun lowest(text: String): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            device.findObjects(By.text(text)).maxByOrNull { it.visibleBounds.centerY() }?.let { return it }
            assertTrue("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() }, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun tap(node: () -> UiObject2) {
        val deadline = System.currentTimeMillis() + 10_000
        while (true) {
            try {
                node().click()
                return
            } catch (stale: androidx.test.uiautomator.StaleObjectException) {
                if (System.currentTimeMillis() >= deadline) throw stale
                Thread.sleep(150)
            }
        }
    }

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun shot(name: String) {
        shell("screencap -p /data/local/tmp/$name")
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "locked save test") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        runBlocking { app.vault.groups.value.filter { it.name in setOf("Locked Work", "Locked Home", "Locked Personal") }.forEach { runCatching { app.vault.deleteGroup(it.id) } } }
        RecentLogins.forget(Target(null, target))
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun aLockedSaveShowsNoUnlockPromptAndAutofillOffersItWhileLocked() {
        runBlocking { if (app.vault.stage.value == Stage.Unlocked) app.vault.lock() }
        assertEquals(Stage.Locked, app.vault.stage.value)
        runBlocking {
            app.locked.clear()
            app.vault.lock()
        }
        form()
        type("Username", "locked@example.com")
        type("Password", "locked-pass-1")
        submit()
        confirmation()
        assertTrue("never a second Save button", device.wait(Until.findObject(By.text("Save").pkg(app.packageName)), 500) == null)
        val unlock = device.findObject(By.text(app.getString(R.string.unlock_button)).pkg(app.packageName))
        assertEquals("the locked confirmation asks for no unlock", null, unlock)
        waitFor("the draft is kept on this phone") { app.locked.load().any { it.username == "locked@example.com" && it.password == "locked-pass-1" } }
        waitFor("the save is logged as saved") { Diagnostics.records().any { it.area == "autofill" && it.message.startsWith("saved: ") } }
        assertEquals("the vault stays locked after a locked save", Stage.Locked, app.vault.stage.value)
        assertEquals("nothing was written to the vault while locked", 0, app.vault.entries.value.count { it.username == "locked@example.com" })

        form()
        field("Username").click()
        val title = Matcher.title(app, Target(null, target))
        pick(title)
        assertEquals("the vault is still locked while the login is offered", Stage.Locked, app.vault.stage.value)
        shot("inbox-autofill-locked.png")
        device.pressBack()
    }

    @Test
    fun aLockedSaveNeverShowsRecentGeneratedPasswords() {
        val made = listOf("locked-secret-1", "locked-fresh-1")
        try {
            runBlocking {
                app.locked.clear()
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(arguments.getString("password")!!)
                    app.vault.enter()
                }
                app.vault.keepGenerated(made[0], "github.com", null, "someone@example.com")
            }
            runBlocking { app.vault.lock() }
            assertTrue("the recent list is forgotten when the vault locks", app.generated.items.value.none { it.password == made[0] })
            form()
            type("Username", "lockedrecent@example.com")
            type("Password", "locked-pass-4")
            submit()
            confirmation()
            pick(app.getString(R.string.autofill_change)).click()
            sheet()
            assertEquals("no generated passwords link while locked", null, device.findObject(By.text(app.getString(R.string.generated_title)).pkg(app.packageName)))
            runBlocking {
                app.vault.keepGenerated(made[1], null, target, null)
                assertTrue("a locked generation keeps the history out of memory", app.generated.items.value.isEmpty())
                assertTrue("the locked generation is still kept on disk", app.generated.load().any { it.password == made[1] })
            }
            assertEquals("still no generated passwords link after a locked generation", null, device.findObject(By.text(app.getString(R.string.generated_title)).pkg(app.packageName)))
            device.pressBack()
        } finally {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(arguments.getString("password")!!)
                    app.vault.enter()
                }
                app.generated.load().filter { it.password in made }.forEach { runCatching { app.vault.forgetGenerated(it.id) } }
            }
        }
    }

    @Test
    fun aCoreLockForgetsTheGeneratedPasswordsInMemory() {
        val made = listOf("core-lock-secret-1", "core-lock-fresh-1")
        try {
            runBlocking {
                app.vault.lock()
                app.vault.unlock(arguments.getString("password")!!)
                app.vault.enter()
                app.vault.keepGenerated(made[0], "github.com", null, "one@example.com")
                assertTrue("the recent list is published while unlocked", app.generated.items.value.any { it.password == made[0] })
            }
            runBlocking {
                app.vault.lockCoreForTest()
                runCatching { app.vault.reload() }
                assertEquals("a core Locked error closes the unlocked session", Stage.Locked, app.vault.stage.value)
                assertTrue("the recent list is forgotten when the core closes", app.generated.items.value.isEmpty())
                app.vault.keepGenerated(made[1], null, target, null)
                assertTrue("a generation after the core lock stays out of memory", app.generated.items.value.isEmpty())
                assertTrue("the generation is still kept on disk", app.generated.load().any { it.password == made[1] })
            }
        } finally {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(arguments.getString("password")!!)
                    app.vault.enter()
                }
                app.generated.load().filter { it.password in made }.forEach { runCatching { app.vault.forgetGenerated(it.id) } }
            }
        }
    }

    @Test
    fun anUnlockedSaveStaysTheSame() {
        runBlocking {
            app.locked.clear()
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(arguments.getString("password")!!)
                app.vault.enter()
            }
        }
        val inboxBefore = runBlocking { app.vault.activity().count { it.action == "inbox" } }
        form()
        type("Username", "open@example.com")
        type("Password", "open-pass-1")
        submit()
        confirmation()
        waitFor("the login is saved right away") {
            app.vault.entries.value.any { it.username == "open@example.com" } &&
                runBlocking { app.vault.entries.value.find { it.username == "open@example.com" }?.let { app.vault.item(it.id).fields.any { field -> field.name == "password" && field.value == "open-pass-1" } } == true }
        }
        assertTrue("no locked draft is kept for an unlocked save", app.locked.load().isEmpty())
        assertTrue("no locked notice is queued", app.vault.lockedNotice.value == null)
        assertTrue("no inbox activity is recorded", runBlocking { app.vault.activity().count { it.action == "inbox" } == inboxBefore })
    }

    @Test
    fun aLockedPickerUsesTheIndexGroupsAndTitlesAndSavesIntoTheChosenGroup() {
        val where = Target(null, target)
        val title = Matcher.title(app, where)
        val existing = runBlocking {
            app.locked.clear()
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(arguments.getString("password")!!)
                app.vault.enter()
            }
            app.vault.groups.value.filter { it.name == "Locked Work" }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            val work = app.vault.createGroup("Locked Work")
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", title, false),
                    FieldValue("username", "existing@example.com", false),
                    FieldValue("password", "existing-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                work,
            )
        }
        runBlocking { app.vault.lock() }
        form()
        type("Username", "existing@example.com")
        type("Password", "locked-pass-2")
        submit()
        confirmation()
        pick(app.getString(R.string.autofill_change)).click()
        val update = app.getString(R.string.autofill_destination_update, title, "Locked Work")
        sheet()
        pick(update).click()
        pick(app.getString(R.string.autofill_picker_update, title))
        tap { pick(app.getString(R.string.autofill_destination_new)) }
        tap { lowest("Locked Work") }
        val chosen = app.getString(R.string.autofill_destination_new)
        pick(chosen)
        assertEquals("a new group cannot be made while locked", null, device.findObject(By.text(app.getString(R.string.edit_new_group_pill))))
        device.wait(Until.findObject(By.text("Save").pkg(app.packageName)), 5_000).click()
        waitFor("the locked save keeps its destination") {
            app.locked.load().any { it.username == "existing@example.com" && it.password == "locked-pass-2" }
        }
        runBlocking {
            app.vault.unlock(arguments.getString("password")!!)
            app.vault.enter()
        }
        waitFor("the applied login lands in the chosen group") {
            app.vault.entries.value.any { it.username == "existing@example.com" && it.groupName == "Locked Work" && secret(it.id) == "locked-pass-2" }
        }
        assertEquals("the existing login keeps its password", "existing-pass-1", secret(existing))
        assertEquals("the existing login keeps its group", "Locked Work", app.vault.entries.value.first { it.id == existing }.groupName)
    }

    @Test
    fun aLockedSaveUpdatesTheMatchedLoginInItsGroup() {
        val where = Target(null, target)
        val title = Matcher.title(app, where)
        val existing = runBlocking {
            app.locked.clear()
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(arguments.getString("password")!!)
                app.vault.enter()
            }
            app.vault.groups.value.filter { it.name == "Locked Work" }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            val work = app.vault.createGroup("Locked Work")
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", title, false),
                    FieldValue("username", "existing@example.com", false),
                    FieldValue("password", "existing-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                work,
            )
        }
        runBlocking { app.vault.lock() }
        form()
        type("Username", "existing@example.com")
        type("Password", "locked-pass-3")
        submit()
        confirmation()
        pick(app.getString(R.string.autofill_change)).click()
        val update = app.getString(R.string.autofill_destination_update, title, "Locked Work")
        sheet()
        pick(update)
        assertEquals("the primary says update", app.getString(R.string.autofill_save_update), sheet().text)
        device.wait(Until.findObject(By.text(app.getString(R.string.autofill_save_update)).pkg(app.packageName)), 5_000).click()
        waitFor("the locked save keeps its destination") {
            app.locked.load().any { it.username == "existing@example.com" && it.password == "locked-pass-3" }
        }
        runBlocking {
            app.vault.unlock(arguments.getString("password")!!)
            app.vault.enter()
        }
        waitFor("the matched login is updated when unlocked") { secret(existing) == "locked-pass-3" }
        assertEquals("no duplicate login is created", 1, app.vault.entries.value.count { it.username == "existing@example.com" })
        assertEquals("the login keeps its group", "Locked Work", app.vault.entries.value.first { it.id == existing }.groupName)
    }

    private fun secret(id: String): String? = runBlocking { app.vault.item(id) }.fields.firstOrNull { it.name == "password" }?.value
}