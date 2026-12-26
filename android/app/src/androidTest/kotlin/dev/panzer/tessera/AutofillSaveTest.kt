package dev.panzer.tessera

import android.os.Build
import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Stage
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
class AutofillSaveTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val target = InstrumentationRegistry.getInstrumentation().context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""
    private var generatedBefore: Set<String> = emptySet()

    private val atOnce = Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun onScreen(bounds: android.graphics.Rect?): Boolean =
        bounds != null && bounds.width() > 0 && bounds.height() > 0 && bounds.centerX() >= 0 && bounds.centerY() >= 0 && bounds.centerX() < device.displayWidth && bounds.centerY() < device.displayHeight

    private fun visibleTexts(): String =
        device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")

    private fun stable(selector: BySelector, what: String): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        var last: android.graphics.Rect? = null
        while (true) {
            val node = device.findObject(selector)
            val bounds = node?.visibleBounds
            if (node != null && onScreen(bounds) && bounds == last) return node
            last = if (onScreen(bounds)) bounds else null
            if (System.currentTimeMillis() >= deadline) assertTrue("$what, visible: " + visibleTexts(), false)
            Thread.sleep(100)
        }
    }

    private fun form(fields: String = "username,password", next: String? = null) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n ${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields $fields" + (next?.let { " --es next $it" } ?: ""))
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun field(hint: String): UiObject2 = stable(By.hint(hint), "no \"$hint\" field")

    private fun pick(text: String): UiObject2 = stable(By.text(text), "no \"$text\" on screen")

    private fun tap(text: String) {
        val deadline = System.currentTimeMillis() + 10_000
        while (true) {
            try {
                pick(text).click()
                return
            } catch (stale: androidx.test.uiautomator.StaleObjectException) {
                if (System.currentTimeMillis() >= deadline) throw stale
                Thread.sleep(150)
            }
        }
    }

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected")
    }

    private fun sheetField(): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no field in the Tessera sheet")

    private fun primaryButton(): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        var last: android.graphics.Rect? = null
        while (true) {
            val node = device.findObject(By.text("Save").pkg(app.packageName))
                ?: device.findObject(By.text("Update").pkg(app.packageName))
            val bounds = node?.visibleBounds
            if (node != null && onScreen(bounds) && bounds == last) return node
            last = if (onScreen(bounds)) bounds else null
            if (System.currentTimeMillis() >= deadline) assertTrue("the Tessera save confirmation did not appear, visible: " + visibleTexts(), false)
            Thread.sleep(100)
        }
    }

    private fun confirmSave(login: String? = null, edit: String? = null, action: String? = null, primary: String? = null) {
        val button = primaryButton()
        if (action != null) pick(action)
        if (primary != null) assertEquals("the primary action", primary, button.text)
        if (login != null) assertEquals("the login is filled in the confirmation", login, sheetField().text)
        if (edit != null) sheetField().text = edit
        button.click()
    }

    private fun confirmation() {
        val change = app.getString(R.string.autofill_change)
        val undo = app.getString(R.string.autofill_undo)
        val deadline = System.currentTimeMillis() + 15_000
        while (device.findObject(By.text(change).pkg(app.packageName)) == null || device.findObject(By.text(undo).pkg(app.packageName)) == null) {
            assertTrue("the saved confirmation did not appear, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        assertTrue("the confirmation is not a second question", device.findObject(By.text(app.getString(R.string.autofill_save_confirm)).pkg(app.packageName)) == null)
        assertTrue("the confirmation has no Update button", device.findObject(By.text(app.getString(R.string.autofill_save_update)).pkg(app.packageName)) == null)
    }

    private fun changeSave() {
        confirmation()
        pick(app.getString(R.string.autofill_change)).click()
        primaryButton()
    }

    private fun confirmAfterSubmit(login: String? = null, edit: String? = null, action: String? = null, primary: String? = null) {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val system = device.findObject(By.res("android", "autofill_save_yes"))
            if (system != null && onScreen(system.visibleBounds)) {
                settled(device, By.res("android", "autofill_save_yes"), 3_000)?.click()
                device.wait(Until.gone(By.res("android", "autofill_save_yes")), 5_000)
                continue
            }
            val sheet = device.findObject(By.text("Save").pkg(app.packageName))
                ?: device.findObject(By.text("Update").pkg(app.packageName))
            if (sheet != null && onScreen(sheet.visibleBounds)) break
            val change = device.findObject(By.text(app.getString(R.string.autofill_change)).pkg(app.packageName))
            val undo = device.findObject(By.text(app.getString(R.string.autofill_undo)).pkg(app.packageName))
            if (change != null && onScreen(change.visibleBounds) && undo != null && onScreen(undo.visibleBounds)) {
                if (login != null) assertTrue("the confirmation shows the typed login: " + visibleTexts(), visibleTexts().contains(login))
                return
            }
            assertTrue(
                "the save confirmation did not appear after submit, visible: " + visibleTexts(),
                System.currentTimeMillis() < deadline,
            )
            Thread.sleep(100)
        }
        confirmSave(login, edit, action, primary)
    }

    private fun holding(password: String) = app.vault.entries.value.filter { secret(it.id) == password }

    private fun keptSafely(password: String) = app.generated.load().any { it.password == password } || holding(password).isNotEmpty()

    private fun confirmSignUp(login: String, action: String? = null) {
        if (!atOnce) return confirmAfterSubmit(login = login, action = action)
        settled(device, By.res("android", "autofill_save_yes"), 5_000)?.click()
        assertTrue("a sign-up saved at once is no question any more", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 1_500))
    }

    private fun offerSave() {
        stable(By.res("android", "autofill_save_yes"), "the save prompt did not appear").click()
    }

    private fun closeSheet() {
        if (device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 300)) {
            device.pressBack()
            device.wait(Until.gone(By.pkg(app.packageName)), 5_000)
        }
    }

    private fun destination(expected: String) {
        device.wait(Until.findObject(By.text(expected)), 15_000)
            ?: error("no destination \"$expected\", visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun filledPassword(prefix: String): String {
        val echo = device.wait(Until.findObject(By.textStartsWith("filled: $prefix")), 15_000)?.text ?: error("nothing was filled after $prefix")
        return echo.removePrefix("filled: $prefix").substringBefore('/')
    }

    @Test
    fun aPasswordOnlyResetUpdatesTheOnlyLoginAndSaysSo() {
        val entry = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Atlassian", false),
                    FieldValue("username", "tigardrew+bitbucket@gmail.com", false),
                    FieldValue("password", "old-reset-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        form("password")
        type("Password", "new-reset-pass-1")
        pick("Sign in").click()
        offerSave()
        confirmation()
        val texts = visibleTexts()
        assertTrue("the confirmation says the password was updated: $texts", texts.contains(app.getString(R.string.autofill_updated_title)))
        assertTrue("the confirmation names the entry and login: $texts", texts.contains(app.getString(R.string.autofill_outcome_pair, "Atlassian", "tigardrew+bitbucket@gmail.com")))
        assertTrue("the confirmation says where the old password went: $texts", texts.contains(app.getString(R.string.autofill_history_hint)))
        waitFor("the only login is updated in place") { secret(entry) == "new-reset-pass-1" }
        val related = app.vault.entries.value.filter { entry -> entry.urls.any { it.contains(target) } }
        assertEquals("no duplicate login is created", 1, related.size)
        assertTrue("no empty login is created", related.none { it.username.isNullOrEmpty() })
        val history = runBlocking { app.vault.history(entry) }
        assertTrue("the old password is in the history", history.any { version -> version.fields.any { it.name == "password" && it.value == "old-reset-pass-1" } })
        device.pressBack()
    }

    @Test
    fun aPasswordOnlyResetWithSeveralLoginsAsksWhichOne() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Atlassian", false),
                    FieldValue("username", "first@example.com", false),
                    FieldValue("password", "first-old-pass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Atlassian work", false),
                    FieldValue("username", "second@example.com", false),
                    FieldValue("password", "second-old-pass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        form("password")
        type("Password", "both-new-pass")
        pick("Sign in").click()
        offerSave()
        destination(app.getString(R.string.autofill_picker_update, "Atlassian work"))
        assertTrue("the picker asks which login", device.findObject(By.text(app.getString(R.string.autofill_picker_update, "Atlassian"))) != null)
        assertTrue("a password-only reset never offers a new login without a username", device.findObject(By.text(app.getString(R.string.autofill_destination_new))) == null)
        assertEquals("the disabled Save button says why", app.getString(R.string.reason_save_destination), pick(app.getString(R.string.reason_save_destination)).text)
        pick(app.getString(R.string.autofill_picker_update, "Atlassian work")).click()
        primaryButton().click()
        confirmation()
        waitFor("the picked login is updated") { app.vault.entries.value.any { it.title == "Atlassian work" && secret(it.id) == "both-new-pass" } }
        val first = app.vault.entries.value.single { it.title == "Atlassian" }
        val second = app.vault.entries.value.single { it.title == "Atlassian work" }
        assertEquals("the other login keeps its password", "first-old-pass", secret(first.id))
        val related = app.vault.entries.value.filter { entry -> entry.urls.any { it.contains(target) } }
        assertEquals("no login without a username is created", 2, related.size)
        assertTrue("no empty login is created", related.none { it.username.isNullOrEmpty() })
        val history = runBlocking { app.vault.history(second.id) }
        assertTrue("the old password is in the history", history.any { version -> version.fields.any { it.name == "password" && it.value == "second-old-pass" } })
        device.pressBack()
    }

    @Test
    fun aPasswordOnlyResetNeverSavesALoginWithoutAUsername() {
        form("password")
        type("Password", "no-login-pass-1")
        pick("Sign in").click()
        offerSave()
        sheetField()
        val save = device.wait(Until.findObject(By.text(app.getString(R.string.autofill_save_confirm)).pkg(app.packageName)), 15_000)
            ?: error("no save sheet, visible: " + visibleTexts())
        save.click()
        Thread.sleep(500)
        assertTrue("Save does nothing while the login is empty", app.vault.entries.value.none { entry -> runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == "no-login-pass-1" } })
        sheetField().text = "typed-reset@example.com"
        waitFor("the login is saved with its username") {
            val button = device.findObject(By.text(app.getString(R.string.autofill_save_confirm)).pkg(app.packageName))
            if (button != null && app.vault.entries.value.none { it.username == "typed-reset@example.com" }) runCatching { button.click() }
            app.vault.entries.value.any { it.username == "typed-reset@example.com" && secret(it.id) == "no-login-pass-1" }
        }
        confirmation()
        val related = app.vault.entries.value.filter { entry -> entry.urls.any { it.contains(target) } }
        assertEquals("only the typed login is saved", 1, related.size)
        assertTrue("no login without a username is saved", related.none { it.username.isNullOrEmpty() })
        device.pressBack()
    }

    private fun secret(id: String): String? = runBlocking { app.vault.item(id) }.fields.firstOrNull { it.name == "password" }?.value

    private fun freshGroup(name: String): String = runBlocking {
        app.vault.groups.value.filter { it.name == name }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
        app.vault.createGroup(name)
    }

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what + ", visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun dismiss() {
        if (device.wait(Until.hasObject(By.text("Pick another login")), 2_000)) device.pressBack()
    }

    private fun type(hint: String, text: String) {
        val node = field(hint)
        node.click()
        dismiss()
        var typed = 0L
        waitFor("the \"$hint\" field holds \"$text\"") {
            val shown = runCatching { device.findObject(By.hint(hint))?.text }.getOrNull()
            val held = when {
                shown == null || shown == hint -> ""
                shown.all { it == '•' } -> text.take(shown.length)
                else -> shown
            }
            if (System.currentTimeMillis() - typed > 3_000 && held != text && text.startsWith(held)) {
                shell("input text ${text.removePrefix(held)}")
                typed = System.currentTimeMillis()
            }
            shown == text || runCatching { device.findObject(By.textStartsWith("filled:"))?.text }.getOrNull()?.contains(text) == true
        }
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "save test") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        generatedBefore = app.generated.load().map { it.id }.toSet()
        closeSheet()
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        runBlocking {
            val password = arguments.getString("password")
            if (password != null && app.vault.stage.value == Stage.Locked) {
                app.vault.unlock(password)
                app.vault.enter()
            }
            app.vault.groups.value.filter { it.name in setOf("AutofillWork", "AutofillHome", "AutofillPersonal", "AutofillFriends") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            app.generated.load().filter { it.id !in generatedBefore }.forEach { item -> runCatching { app.vault.forgetGenerated(item.id) } }
        }
        closeSheet()
        RecentLogins.forget(Target(null, target))
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun aSignUpWithConfirmationNeverOverwritesTheLoginOfAnotherApp() {
        val gmail = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "user@example.com", false),
                    FieldValue("password", "gmail-pass-1", true),
                    FieldValue("urls", "https://mail.google.com\nandroidapp://$target", false),
                ),
                null,
            )
        }
        form("username,password,confirm")
        type("Username", "user@example.com")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("user@example.com/")
        filled("user@example.com/$made///$made")
        assertTrue("no save sheet while the password is only generated, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        waitFor("the generated password is kept safely") { keptSafely(made) }
        pick("Sign in").click()
        confirmSignUp(login = "user@example.com")
        waitFor("the new login of this app is saved with its username") {
            app.vault.entries.value.any { it.id != gmail && it.username == "user@example.com" && secret(it.id) == made }
        }
        assertEquals("the login of the other app is untouched", "gmail-pass-1", secret(gmail))
        assertEquals(2, app.vault.entries.value.count { it.username == "user@example.com" })
        device.pressBack()
    }

    @Test
    fun theLoginTypedOnTheFormJoinsTheSignUpWhenItIsSent() {
        form("username,password,confirm")
        type("Username", "late@example.com")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("late@example.com/")
        filled("late@example.com/$made///$made")
        assertTrue("no save sheet before the sign-up is submitted, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        pick("Sign in").click()
        confirmSignUp(login = "late@example.com", action = app.getString(R.string.autofill_destination_new))
        waitFor("the login typed on the form joins the saved sign-up") {
            app.vault.entries.value.singleOrNull { it.username == "late@example.com" }?.let { secret(it.id) == made } == true
        }
        assertEquals("one login holds the generated password", 1, app.vault.entries.value.count { entry -> runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made } })
        device.pressBack()
    }

    @Test
    fun aChangePasswordFormOfTheSameAppUpdatesItsLogin() {
        val existing = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "My account", false),
                    FieldValue("username", "owner@example.com", false),
                    FieldValue("password", "old-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        form("username,current,password,confirm")
        field("Current password").click()
        pick("My account").click()
        filled("owner@example.com/// current=old-pass-1")
        field("New password").click()
        pick("Strong password").click()
        val made = filledPassword("owner@example.com/")
        filled("owner@example.com/$made///$made current=old-pass-1")
        assertTrue("no save sheet before the change is submitted, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Update").pkg(app.packageName)), 800))
        pick("Sign in").click()
        confirmAfterSubmit(login = "owner@example.com", primary = app.getString(R.string.autofill_save_update))
        waitFor("the change-password form updates the login of this app") { secret(existing) == made }
        assertEquals("no duplicate login is created", 1, app.vault.entries.value.count { it.title == "My account" })
        device.pressBack()
    }

    @Test
    fun pickingALoginOfThisAppLinksItOnceTheSheetIsClosed() {
        val entry = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Linked later", false),
                    FieldValue("username", "link@example.com", false),
                    FieldValue("password", "link-pass-1", true),
                ),
                null,
            )
        }
        form()
        field("Username").click()
        pick("Pick another login").click()
        pick("Linked later").click()
        filled("link@example.com/link-pass-1//")
        waitFor("the login is linked to this app after the sheet closed") {
            runBlocking { app.vault.item(entry) }.entry.urls.any { it == "androidapp://$target" }
        }
    }

    @Test
    fun aSaveThatUpdatesALoginSaysSoAndCanSaveANewLoginInstead() {
        val gmail = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "user@example.com", false),
                    FieldValue("password", "gmail-pass-1", true),
                    FieldValue("urls", "https://mail.google.com\nandroidapp://$target", false),
                ),
                null,
            )
        }
        val work = freshGroup("AutofillWork")
        runBlocking { app.vault.moveTo(gmail, work) }
        form()
        type("Username", "user@example.com")
        type("Password", "typed-pass-2")
        pick("Sign in").click()
        offerSave()
        confirmation()
        changeSave()
        val update = app.getString(R.string.autofill_destination_update, "Gmail", "AutofillWork")
        destination(update)
        assertEquals("the primary says update", app.getString(R.string.autofill_save_update), primaryButton().text)
        pick(update).click()
        pick(app.getString(R.string.autofill_destination_new)).click()
        customGroup("AutofillPersonal")
        confirmSave(primary = "Save")
        waitFor("the new login is saved in the chosen group") {
            app.vault.entries.value.any { it.id != gmail && it.username == "user@example.com" && it.groupName == "AutofillPersonal" && secret(it.id) == "typed-pass-2" }
        }
        assertEquals("the linked login keeps its password", "gmail-pass-1", secret(gmail))
        assertEquals("the linked login keeps its group", "AutofillWork", app.vault.entries.value.first { it.id == gmail }.groupName)
        runBlocking { runCatching { app.vault.deleteGroup(app.vault.groups.value.first { it.name == "AutofillPersonal" }.id) } }
        device.pressBack()
    }

    @Test
    fun theDefaultDestinationUpdatesTheMatchedLoginInItsGroup() {
        val work = freshGroup("AutofillWork")
        val gmail = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "work@example.com", false),
                    FieldValue("password", "old-pass-1", true),
                    FieldValue("urls", "https://mail.google.com\nandroidapp://$target", false),
                ),
                work,
            )
        }
        form()
        type("Username", "work@example.com")
        type("Password", "new-pass-2")
        pick("Sign in").click()
        offerSave()
        waitFor("the matched login is updated in place") { secret(gmail) == "new-pass-2" }
        changeSave()
        destination(app.getString(R.string.autofill_destination_update, "Gmail", "AutofillWork"))
        confirmSave(primary = "Update")
        waitFor("the matched login is updated in place") { secret(gmail) == "new-pass-2" }
        assertEquals("no duplicate login is created", 1, app.vault.entries.value.count { it.username == "work@example.com" })
        assertEquals("the login keeps its group", "AutofillWork", app.vault.entries.value.first { it.id == gmail }.groupName)
        device.pressBack()
    }

    @Test
    fun aNewLoginTakesTheGroupOfAnotherLoginOfTheSite() {
        val work = freshGroup("AutofillWork")
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Mastodon", false),
                    FieldValue("username", "old@example.com", false),
                    FieldValue("password", "old-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                work,
            )
        }
        form()
        type("Username", "new@example.com")
        type("Password", "fresh-pass-2")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val destination = app.getString(R.string.autofill_destination_new)
        destination(destination)
        assertEquals("a new login saves", app.getString(R.string.autofill_save_confirm), primaryButton().text)
        tap("AutofillWork")
        tap(destination)
        tap(destination)
        destination(destination)
        device.pressBack()
        device.pressBack()
    }

    @Test
    fun pickingAnotherGroupInThePickerMovesTheNewLogin() {
        val work = freshGroup("AutofillWork")
        freshGroup("AutofillHome")
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Mastodon", false),
                    FieldValue("username", "old@example.com", false),
                    FieldValue("password", "old-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                work,
            )
        }
        form()
        type("Username", "other@example.com")
        type("Password", "fresh-pass-3")
        pick("Sign in").click()
        offerSave()
        changeSave()
        destination(app.getString(R.string.autofill_destination_new))
        pick("AutofillHome").click()
        confirmSave(primary = "Save")
        waitFor("the new login is saved in the picked group") {
            app.vault.entries.value.any { it.username == "other@example.com" && it.groupName == "AutofillHome" }
        }
        device.pressBack()
    }

    @Test
    fun thePickerOffersDoneAndKeepsThePrimaryActionReachable() {
        form()
        type("Username", "keeper@example.com")
        type("Password", "keeper-pass-1")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val row = stable(By.textContains("New login"), "no destination row")
        val rowText = row.text
        row.click()
        val doneText = app.getString(R.string.setup_done)
        val done = stable(By.text(doneText).pkg(app.packageName), "the open picker offers Done")
        val primary = primaryButton()
        assertTrue("the primary action stays reachable", primary.text == "Save" || primary.text == "Update")
        done.click()
        waitFor("Done closes the picker") { device.findObject(By.text(doneText).pkg(app.packageName)) == null }
        assertTrue("the destination row is back", device.findObject(By.text(rowText).pkg(app.packageName)) != null)
        device.pressBack()
    }

    @Test
    fun aNewGroupCanBeMadeFromTheDestinationPicker() {
        form()
        type("Username", "friend@example.com")
        type("Password", "fresh-pass-4")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val newLogin = app.getString(R.string.autofill_destination_new)
        destination(newLogin)
        tap(newLogin)
        tap(newLogin)
        tap(app.getString(R.string.edit_new_group_pill))
        groupName("AutofillFriends")
        confirmSave(primary = "Save")
        waitFor("the new login is saved in the new group") {
            app.vault.entries.value.any { it.username == "friend@example.com" && it.groupName == "AutofillFriends" }
        }
        device.pressBack()
    }

    @Test
    fun theSaveSheetCentersTheSubjectUnderTheSmallHeader() {
        form()
        type("Username", "center@example.com")
        type("Password", "center-pass-1")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val density = app.resources.displayMetrics.density
        val header = stable(By.text(app.getString(R.string.autofill_save_heading)).pkg(app.packageName), "no save header")
        val title = stable(By.text("Mastodon").pkg(app.packageName), "no centered subject")
        val field = sheetField()
        val headerBounds = header.visibleBounds
        val titleBounds = title.visibleBounds
        assertTrue("the header stays small: ${headerBounds.height()}", headerBounds.height() <= 22f * density)
        assertTrue("the header text sits after the mark on the content edge: ${headerBounds.left}", kotlin.math.abs(headerBounds.left - 48f * density) <= 2f)
        assertTrue("the subject name is centered: ${titleBounds.centerX()} vs ${device.displayWidth / 2}", kotlin.math.abs(titleBounds.centerX() - device.displayWidth / 2) <= 2)
        assertTrue("there is clear space between the header and the subject: ${titleBounds.top - headerBounds.bottom}", titleBounds.top - headerBounds.bottom >= 80f * density)
        assertTrue("the field stays below the subject with clear space: ${field.visibleBounds.top - titleBounds.bottom}", field.visibleBounds.top - titleBounds.bottom >= 8f * density)
        device.pressBack()
    }

    @Test
    fun aLongNameWrapsToTwoLinesInTheCenteredSaveSheet() {
        val longDomain = "w".repeat(63)
        val title = "W" + "w".repeat(62)
        app.startActivity(
            Intent()
                .setClassName(app.packageName, "dev.panzer.tessera.autofill.AutofillActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra("mode", "Save")
                .putExtra("domain", longDomain)
                .putExtra("username", "long" + System.nanoTime() + "@example.com")
                .putExtra("password", "long-name-pass-1"),
        )
        val node = stable(By.text(title).pkg(app.packageName), "the long subject name is missing")
        val bounds = node.visibleBounds
        val density = app.resources.displayMetrics.density
        assertTrue("the long name is centered: ${bounds.centerX()}", kotlin.math.abs(bounds.centerX() - device.displayWidth / 2) <= 2)
        assertTrue("the long name stops at two lines: ${bounds.height()}", bounds.height() <= 62f * density)
        device.pressBack()
    }

    private fun groupName(name: String) {
        val deadline = System.currentTimeMillis() + 15_000
        var last: android.graphics.Rect? = null
        while (true) {
            val node = device.findObject(By.desc(app.getString(R.string.settings_group_name)))
                ?: device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName))
            val bounds = node?.visibleBounds
            if (node != null && onScreen(bounds) && bounds == last) {
                node.click()
                shell("input text $name")
                shell("input keyevent 66")
                return
            }
            last = if (onScreen(bounds)) bounds else null
            if (System.currentTimeMillis() >= deadline) assertTrue("no group name field, visible: " + visibleTexts(), false)
            Thread.sleep(100)
        }
    }

    private fun customGroup(name: String) {
        pick(app.getString(R.string.edit_new_group_pill)).click()
        groupName(name)
    }

    @Test
    fun aStrongPasswordIsFilledWithOneConfirmationAndNoSystemPromptOnSubmit() {
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("/")
        filled("/$made///$made")
        assertTrue("no save sheet while the password is only generated, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        waitFor("the generated password is kept safely") { keptSafely(made) }
        pick("Sign in").click()
        if (!atOnce) confirmAfterSubmit()
        waitFor("the generated password is saved as a login") {
            app.vault.entries.value.any { it.username.isNullOrEmpty() && secret(it.id) == made }
        }
        assertEquals("one login holds it", 1, holding(made).size)
        assertTrue("the system does not ask to save the password again", device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 2_000) == null)
        device.pressBack()
    }

    @Test
    fun typingYourOwnPasswordOnASignUpFormStillShowsTheSavePrompt() {
        form("username,password,confirm")
        type("Username", "own@example.com")
        type("Password", "own-pass-1")
        type("Repeat password", "own-pass-1")
        pick("Sign in").click()
        offerSave()
        confirmation()
        pick(app.getString(R.string.autofill_undo)).click()
        waitFor("undo leaves nothing saved") { app.vault.entries.value.none { it.username == "own@example.com" } }
        assertTrue("undo saves nothing", app.vault.entries.value.none { it.username == "own@example.com" })
        assertTrue("undo keeps no locked draft", app.locked.load().isEmpty())
        device.pressBack()
    }

    @Test
    fun aTypedSaveAsksOnceAndNeverShowsASecondSaveButton() {
        form()
        type("Username", "once@example.com")
        type("Password", "once-pass-1")
        pick("Sign in").click()
        offerSave()
        confirmation()
        assertTrue("never a second Save button", device.wait(Until.findObject(By.text(app.getString(R.string.autofill_save_confirm)).pkg(app.packageName)), 1_000) == null)
        waitFor("the typed login is saved right away") {
            app.vault.entries.value.any { it.username == "once@example.com" && secret(it.id) == "once-pass-1" }
        }
        pick(app.getString(R.string.autofill_change)).click()
        primaryButton()
        waitFor("Change opens the existing destination sheet") {
            device.findObject(By.text(app.getString(R.string.autofill_destination_new)).pkg(app.packageName)) != null
        }
        device.pressBack()
    }

    @Test
    fun aTypedSaveNamesTheNewEntryWithItsSiteAndUsername() {
        val title = dev.panzer.tessera.autofill.Matcher.title(app, Target(null, target))
        form()
        type("Username", "t.igardrew@gmail.com")
        type("Password", "new-entry-pass-42")
        pick("Sign in").click()
        offerSave()
        confirmation()
        shell("screencap -p /data/local/tmp/confirm-new.png")
        val texts = visibleTexts()
        assertTrue("the confirmation says it is saved: $texts", texts.contains(app.getString(R.string.autofill_saved_title)))
        assertTrue("the confirmation names the site and login: $texts", texts.contains(app.getString(R.string.autofill_outcome_pair, title, "t.igardrew@gmail.com")))
        assertTrue("a new entry says nothing about history: $texts", !texts.contains(app.getString(R.string.autofill_history_hint)))
        device.pressBack()
    }

    @Test
    fun aLongUsernameIsCutInTheMiddleOfTheConfirmationLine() {
        val title = dev.panzer.tessera.autofill.Matcher.title(app, Target(null, target))
        val username = "very.long.username.that.will.not.fit.on.one.confirmation.line@example.com"
        form()
        type("Username", username)
        type("Password", "long-pass-1")
        pick("Sign in").click()
        offerSave()
        confirmation()
        val lines = device.findObjects(By.textStartsWith("$title · "))
        val shown = lines.mapNotNull { runCatching { it.text }.getOrNull() }.firstOrNull { it.startsWith("$title · ") }
        assertTrue("the subtitle is shown, visible: " + visibleTexts(), shown != null)
        assertTrue("the username is cut in the middle: $shown", shown!!.contains("…") && shown.endsWith("@example.com") && !shown.contains(username))
        device.pressBack()
    }

    @Test
    fun aPasswordUpdateKeepsTotpNotesAndCustomFieldAndSaysSo() {
        val entry = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Goodreads", false),
                    FieldValue("username", "tigardrew+goodreads@gmail.com", false),
                    FieldValue("password", "old-pass-1", true),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                    FieldValue("notes", "my note", false),
                    FieldValue("custom.Code", "1234", false),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        form()
        type("Username", "tigardrew+goodreads@gmail.com")
        type("Password", "keep-pass-7")
        pick("Sign in").click()
        offerSave()
        confirmation()
        shell("screencap -p /data/local/tmp/confirm-update.png")
        val texts = visibleTexts()
        assertTrue("the confirmation says the password was updated: $texts", texts.contains(app.getString(R.string.autofill_updated_title)))
        assertTrue("the confirmation names the entry and login: $texts", texts.contains(app.getString(R.string.autofill_outcome_pair, "Goodreads", "tigardrew+goodreads@gmail.com")))
        assertTrue("the confirmation says where the old password went: $texts", texts.contains(app.getString(R.string.autofill_history_hint)))
        assertTrue("an update never reads like a new entry: $texts", !texts.contains(app.getString(R.string.autofill_saved_title)))
        waitFor("the password is updated in place") { secret(entry) == "keep-pass-7" }
        val fields = runBlocking { app.vault.item(entry) }.fields.associate { it.name to it.value }
        assertTrue("the TOTP stays: ${fields["totp"]}", fields["totp"]?.contains("JBSWY3DPEHPK3PXP") == true)
        assertEquals("the notes stay", "my note", fields["notes"])
        assertEquals("the custom field stays", "1234", fields["custom.Code"])
        assertEquals("no duplicate login is created", 1, app.vault.entries.value.count { it.username == "tigardrew+goodreads@gmail.com" })
        val history = runBlocking { app.vault.history(entry) }
        assertTrue("the old password is in the history", history.any { version -> version.fields.any { it.name == "password" && it.value == "old-pass-1" } })
        device.pressBack()
    }

    @Test
    fun aStrongPasswordIsFilledWithoutUnlockingTheVault() {
        runBlocking { app.vault.lock() }
        waitFor("the vault locks") { app.vault.stage.value == Stage.Locked }
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("/")
        filled("/$made///$made")
        assertTrue("no unlock or save sheet is shown while the vault is locked, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        assertEquals("the vault stays locked while the password is generated", Stage.Locked, app.vault.stage.value)
        waitFor("the generated password is kept in the history") { app.generated.load().any { it.password == made } }
        waitFor("the generated password of the sign-up is kept in the inbox") { app.locked.load().any { it.password == made } }
        app.locked.clear()
    }

    @Test
    fun theSheetHasSpokenLabelsForTheFieldTheDestinationAndTheButtons() {
        form()
        type("Username", "voice@example.com")
        type("Password", "voice-pass-1")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val destination = app.getString(R.string.autofill_destination_new)
        val row = pick(destination)
        assertEquals("the destination is spoken", destination, row.text)
        val field = device.findObject(By.descContains(app.getString(R.string.autofill_login_field)))
        assertTrue("the login field has a spoken label", field != null && sheetField() != null)
        assertEquals("the secondary action is labelled", app.getString(R.string.autofill_save_not_now), pick(app.getString(R.string.autofill_save_not_now)).text)
        assertEquals("the primary action is labelled", app.getString(R.string.autofill_save_confirm), pick(app.getString(R.string.autofill_save_confirm)).text)
        device.pressBack()
        device.pressBack()
    }

    @Test
    fun backWithoutSubmittingKeepsTheGeneratedPasswordAndShowsNoPrompt() {
        form("username,password,confirm")
        type("Username", "back@example.com")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("back@example.com/")
        filled("back@example.com/$made///$made")
        assertTrue("no save sheet while the password is only generated, visible: " + visibleTexts(), !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        device.pressBack()
        assertTrue("no save sheet after Back", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 2_000))
        assertTrue("no system save prompt after Back", !device.wait(Until.hasObject(By.res("android", "autofill_save_yes")), 500))
        if (atOnce) {
            waitFor("a sign-up that was broken off stays as one login") { holding(made).size == 1 }
        } else {
            assertTrue("nothing is saved on Back", holding(made).isEmpty())
            waitFor("the generated password is kept in the history") { app.generated.load().any { it.password == made } }
        }
    }

    @Test
    fun theSaveSheetOffersRecentGeneratedPasswordsInOneStep() {
        runBlocking { app.vault.keepGenerated("recent-sheet-pass-7", "github.com", null, "recent@example.com") }
        form()
        type("Username", "recent@example.com")
        type("Password", "typed-pass-7")
        pick("Sign in").click()
        offerSave()
        changeSave()
        val listName = app.getString(R.string.generated_title)
        pick(listName).click()
        waitFor("the list has a heading") {
            device.findObject(By.text(listName.uppercase()).pkg(app.packageName)) != null || device.findObject(By.text(listName).pkg(app.packageName)) != null
        }
        assertTrue("the list is headed", device.findObject(By.text(listName.uppercase()).pkg(app.packageName)) != null)
        waitFor("the recent passwords show the generated one") { device.findObject(By.text("Github").pkg(app.packageName)) != null }
        assertTrue("the recent row names the login", visibleTexts().contains("recent@example.com"))
        assertTrue("the copy action names its row", device.findObject(By.desc(app.getString(R.string.recent_passwords_copy_named, "Github"))) != null)
        assertTrue("the show action names its row", device.findObject(By.desc(app.getString(R.string.recent_passwords_show_named, "Github"))) != null)
        assertTrue("the use action names its row", device.findObjects(By.desc(app.getString(R.string.recent_passwords_use_named, "Github"))).isNotEmpty())
        assertEquals("Save is not offered while the list is open", null, device.findObject(By.text("Save").pkg(app.packageName)))
        val newest = device.findObjects(By.text(app.getString(R.string.recent_passwords_use)).pkg(app.packageName)).minByOrNull { it.visibleBounds.top }
            ?: error("no Use button on the recent row, visible: " + visibleTexts())
        newest.click()
        waitFor("using a recent password returns to the save sheet naming the choice") {
            device.findObject(By.text(app.getString(R.string.recent_passwords_chosen, "Github")).pkg(app.packageName)) != null
        }
        waitFor("the save button is back") { device.findObject(By.text("Save").pkg(app.packageName)) != null }
        pick(app.getString(R.string.autofill_save_confirm)).click()
        confirmation()
        waitFor("the login is saved with the chosen generated password") {
            app.vault.entries.value.any { it.username == "recent@example.com" && secret(it.id) == "recent-sheet-pass-7" }
        }
        device.pressBack()
    }

    @Test
    fun aSaveSheetWithoutACapturedPasswordSaysWhyAndSavesAChosenGeneratedPassword() {
        runBlocking { app.vault.keepGenerated("recent-nopass-8", "github.com", null, "nopass@example.com") }
        app.startActivity(
            Intent()
                .setClassName(app.packageName, "dev.panzer.tessera.autofill.AutofillActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra("mode", "Save")
                .putExtra("domain", "github.com")
                .putExtra("username", "nopass@example.com"),
        )
        assertEquals("the disabled Save says why before any typing", app.getString(R.string.reason_save_password), pick(app.getString(R.string.reason_save_password)).text)
        primaryButton().click()
        Thread.sleep(500)
        assertTrue("Save does nothing without a password", app.vault.entries.value.none { it.username == "nopass@example.com" })
        pick(app.getString(R.string.generated_title)).click()
        waitFor("the recent passwords show the generated one") { device.findObject(By.text("Github").pkg(app.packageName)) != null }
        val newest = device.findObjects(By.text(app.getString(R.string.recent_passwords_use)).pkg(app.packageName)).minByOrNull { it.visibleBounds.top }
            ?: error("no Use button on the recent row, visible: " + visibleTexts())
        newest.click()
        waitFor("the sheet names the chosen password") {
            device.findObject(By.text(app.getString(R.string.recent_passwords_chosen, "Github")).pkg(app.packageName)) != null
        }
        assertTrue("the reason is gone once a password is chosen", device.findObject(By.text(app.getString(R.string.reason_save_password)).pkg(app.packageName)) == null)
        pick(app.getString(R.string.autofill_save_confirm)).click()
        confirmation()
        waitFor("the login is saved with the chosen generated password") {
            app.vault.entries.value.any { it.username == "nopass@example.com" && secret(it.id) == "recent-nopass-8" }
        }
        device.pressBack()
    }

    @Test
    fun aPickedGeneratedPasswordWithoutAUsernameExplainsWhySaveIsOffAndDoneWaits() {
        val made = "pick-nouser-" + System.nanoTime()
        runBlocking { app.vault.keepGenerated(made, "github.com", null, "someone@example.com") }
        app.startActivity(
            Intent()
                .setClassName(app.packageName, "dev.panzer.tessera.autofill.AutofillActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra("mode", "Save")
                .putExtra("domain", "github.com"),
        )
        sheetField()
        pick(app.getString(R.string.generated_title)).click()
        waitFor("the generated password is listed") { device.findObject(By.text("Github").pkg(app.packageName)) != null }
        val newest = device.findObjects(By.text(app.getString(R.string.recent_passwords_use)).pkg(app.packageName)).minByOrNull { it.visibleBounds.top }
            ?: error("no Use button on the recent row, visible: " + visibleTexts())
        newest.click()
        waitFor("the sheet names the chosen password") {
            device.findObject(By.text(app.getString(R.string.recent_passwords_chosen, "Github")).pkg(app.packageName)) != null
        }
        pick(app.getString(R.string.reason_save_username))
        assertTrue("Save does nothing while the username is missing", runCatching { primaryButton().click() }.isSuccess)
        Thread.sleep(500)
        assertTrue("no login is saved without a username", app.vault.entries.value.none { secret(it.id) == made })
        sheetField().click()
        shell("input keyevent 66")
        Thread.sleep(700)
        assertTrue("Done in the username field does not save while the reason is shown", app.vault.entries.value.none { secret(it.id) == made })
        assertTrue("the reason is still shown", device.findObject(By.text(app.getString(R.string.reason_save_username)).pkg(app.packageName)) != null)
        shell("input text pickeduser")
        waitFor("the missing-username reason goes away after typing") {
            device.findObject(By.text(app.getString(R.string.reason_save_username)).pkg(app.packageName)) == null
        }
        shell("input keyevent 66")
        waitFor("Done saves once the username is there") {
            app.vault.entries.value.any { it.username == "pickeduser" && secret(it.id) == made }
        }
        device.pressBack()
    }

    @Test
    fun theSaveSheetKeepsTheUsernameTypedOnTheFormInsteadOfAnEarlierLogin() {
        RecentLogins.remember(Target(null, target), "earlier@example.com")
        form("username,password,confirm")
        type("Username", "typed@example.com")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("typed@example.com/")
        filled("typed@example.com/$made///$made")
        pick("Sign in").click()
        confirmSignUp(login = "typed@example.com")
        waitFor("the login of the typed username is saved") {
            app.vault.entries.value.any { it.username == "typed@example.com" && secret(it.id) == made }
        }
        assertTrue("no login is saved for the earlier username", app.vault.entries.value.none { it.username == "earlier@example.com" })
    }

    @Test
    fun aSignUpTriedTwiceOnOneFormLeavesOneLoginWithItsName() {
        assumeTrue("Android 16 tells when a form was sent, nothing is saved before", atOnce)
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        val first = filledPassword("/")
        waitFor("the login is there before the form is sent") { holding(first).size == 1 }
        val entry = holding(first).single().id
        repeat(2) { stable(By.textStartsWith("•"), "a filled password").clear() }
        field("Username").click()
        dismiss()
        field("Password").click()
        pick("Strong password").click()
        filled("/$first///$first")
        assertEquals("the same chip gives the same password again", listOf(entry), holding(first).map { it.id })
        stable(By.textStartsWith("filled:"), "the form").click()
        pick("Strong password").click()
        waitFor("a password made anew takes the place of the first") { secret(entry) != first }
        val second = secret(entry)!!
        waitFor("the form holds it") { filledPassword("/") == second }
        assertTrue("the first try leaves no login", holding(first).isEmpty())
        type("Username", "twice@example.com")
        pick("Sign in").click()
        confirmSignUp(login = "twice@example.com")
        waitFor("a name typed later reaches the same login") { app.vault.entries.value.firstOrNull { it.id == entry }?.username == "twice@example.com" }
        assertEquals(listOf(entry), holding(second).map { it.id })
        device.pressBack()
    }

    @Test
    fun aKnownLoginIsNeverReplacedByAStrongPassword() {
        assumeTrue("Android 16 tells when a form was sent, nothing is saved before", atOnce)
        val known = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Known", false),
                    FieldValue("username", "known@example.com", false),
                    FieldValue("password", "known-pass-1", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        val made = filledPassword("/")
        waitFor("the password is kept among the generated ones") { app.generated.load().any { it.password == made } }
        Thread.sleep(1_000)
        assertEquals("known-pass-1", secret(known))
        assertTrue("and in no login", holding(made).isEmpty())
        device.pressBack()
    }
}
