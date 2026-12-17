package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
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

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun form(fields: String = "username,password", next: String? = null) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n ${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields $fields" + (next?.let { " --es next $it" } ?: ""))
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() })
    }

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() })

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() })

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected")
    }

    private fun sheetField(): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no field in the Tessera sheet")

    private fun confirmSave(login: String? = null, edit: String? = null, action: String? = null) {
        val button = device.wait(Until.findObject(By.text("Save").pkg(app.packageName)), 15_000)
            ?: error("the Tessera save confirmation did not appear, visible: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() })
        if (action != null) {
            val deadline = System.currentTimeMillis() + 10_000
            while (device.findObject(By.text(action)) == null) {
                assertTrue("the sheet says \"$action\", visible: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() }, System.currentTimeMillis() < deadline)
                Thread.sleep(100)
            }
        }
        if (login != null) assertEquals("the login is filled in the confirmation", login, sheetField().text)
        if (edit != null) sheetField().text = edit
        button.click()
    }

    private fun filledPassword(prefix: String): String {
        val echo = device.wait(Until.findObject(By.textStartsWith("filled: $prefix")), 15_000)?.text ?: error("nothing was filled after $prefix")
        return echo.removePrefix("filled: $prefix").substringBefore('/')
    }

    private fun secret(id: String): String? = runBlocking { app.vault.item(id) }.fields.firstOrNull { it.name == "password" }?.value

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun dismiss() {
        if (device.wait(Until.hasObject(By.text("Pick another login")), 2_000)) device.pressBack()
    }

    private fun type(hint: String, text: String) {
        field(hint).click()
        dismiss()
        shell("input text $text")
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
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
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
        confirmSave(edit = "user@example.com")
        val made = filledPassword("user@example.com/")
        filled("user@example.com/$made///$made")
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
        confirmSave(action = app.getString(R.string.autofill_sheet_new))
        val made = filledPassword("late@example.com/")
        waitFor("the generated password is saved as a login") {
            app.vault.entries.value.any { it.username.isNullOrEmpty() && secret(it.id) == made }
        }
        pick("Sign in").click()
        device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click() ?: error("the save prompt did not appear")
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
        confirmSave()
        val made = filledPassword("owner@example.com/")
        filled("owner@example.com/$made///$made current=old-pass-1")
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
        form()
        type("Username", "user@example.com")
        type("Password", "typed-pass-2")
        pick("Sign in").click()
        device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click() ?: error("the save prompt did not appear")
        val update = app.getString(R.string.autofill_sheet_update, "Gmail")
        val deadline = System.currentTimeMillis() + 15_000
        while (device.findObject(By.text(update)) == null) {
            assertTrue("the sheet says \"$update\", visible: " + device.findObjects(By.textContains("")).joinToString { it.text.orEmpty() }, System.currentTimeMillis() < deadline)
            Thread.sleep(150)
        }
        pick(app.getString(R.string.autofill_sheet_as_new)).click()
        waitFor("the new login is saved as a separate entry") {
            app.vault.entries.value.any { it.id != gmail && it.username == "user@example.com" && secret(it.id) == "typed-pass-2" }
        }
        assertEquals("the linked login keeps its password", "gmail-pass-1", secret(gmail))
        device.pressBack()
    }

    @Test
    fun aStrongPasswordIsFilledWithOneConfirmationAndNoSystemPromptOnSubmit() {
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        confirmSave(action = app.getString(R.string.autofill_sheet_new))
        val made = filledPassword("/")
        filled("/$made///$made")
        waitFor("the generated password is saved as a login") {
            app.vault.entries.value.any { it.username.isNullOrEmpty() && secret(it.id) == made }
        }
        pick("Sign in").click()
        assertTrue("the system does not ask to save the password again", device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 3_000) == null)
        device.pressBack()
    }

    @Test
    fun typingYourOwnPasswordOnASignUpFormStillShowsTheSavePrompt() {
        form("username,password,confirm")
        type("Username", "own@example.com")
        type("Password", "own-pass-1")
        type("Repeat password", "own-pass-1")
        pick("Sign in").click()
        val offer = device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000) ?: error("the save prompt did not appear")
        offer.click()
        pick("Not now").click()
        device.pressBack()
    }

    @Test
    fun aStrongPasswordIsFilledWithoutUnlockingTheVault() {
        app.vault.lock()
        form("username,password,confirm")
        field("Password").click()
        pick("Strong password").click()
        pick("Unlock")
        device.pressBack()
        val made = filledPassword("/")
        filled("/$made///$made")
        assertEquals("the vault stays locked while the password is generated", Stage.Locked, app.vault.stage.value)
        assertTrue("the generated password is kept in the history", app.generated.load().any { it.password == made })
    }
}
