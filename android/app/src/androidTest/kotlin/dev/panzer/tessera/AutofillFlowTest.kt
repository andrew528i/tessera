package dev.panzer.tessera

import android.app.Notification
import android.app.NotificationManager
import android.content.ClipboardManager
import android.content.Intent
import android.service.notification.StatusBarNotification
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.SmsCode
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.quick.QuickActivity
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class AutofillFlowTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private companion object {
        const val MAX_SCREENS = 4
    }

    private val arguments = InstrumentationRegistry.getArguments()

    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication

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

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected")
    }

    private fun sheetField(): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no field in the Tessera sheet")

    private fun password(prefix: String): String {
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

    private fun clipboard(): String? {
        var text: String? = null
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            text = app.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
        }
        return text
    }

    private fun clearClipboard() = InstrumentationRegistry.getInstrumentation().runOnMainSync { app.getSystemService(ClipboardManager::class.java).clearPrimaryClip() }

    private fun dismiss() {
        if (device.wait(Until.hasObject(By.text("Pick another login")), 2_000)) device.pressBack()
    }

    private fun confirmSave(login: String? = null, edit: String? = null) {
        var button = device.wait(Until.findObject(By.text("Save").pkg(app.packageName)), 15_000)
        if (button == null) button = device.findObject(By.text("Update").pkg(app.packageName))
        if (button == null) error("the Tessera save confirmation did not appear, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
        if (login != null) assertEquals("the login is filled in the confirmation", login, sheetField().text)
        if (edit != null) sheetField().text = edit
        button.click()
    }

    private fun confirmAfterSubmit(login: String? = null, edit: String? = null) {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val system = device.findObject(By.res("android", "autofill_save_yes"))
            if (system != null && system.visibleBounds != null && system.visibleBounds.width() > 0) {
                system.click()
                device.wait(Until.gone(By.res("android", "autofill_save_yes")), 5_000)
                continue
            }
            val sheet = device.findObject(By.text("Save").pkg(app.packageName))
                ?: device.findObject(By.text("Update").pkg(app.packageName))
            if (sheet != null && sheet.visibleBounds != null && sheet.visibleBounds.width() > 0) break
            val change = device.findObject(By.text(app.getString(R.string.autofill_change)).pkg(app.packageName))
            val undo = device.findObject(By.text(app.getString(R.string.autofill_undo)).pkg(app.packageName))
            if (change != null && change.visibleBounds != null && change.visibleBounds.width() > 0 && undo != null && undo.visibleBounds != null && undo.visibleBounds.width() > 0) return
            val visible = device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")
            assertTrue("the save confirmation did not appear after submit, visible: $visible", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        confirmSave(login, edit)
    }

    private fun leave() {
        device.pressBack()
        device.pressBack()
    }

    @Before
    fun forgetRecentLogins() {
        RecentLogins.forget(Target(null, InstrumentationRegistry.getInstrumentation().context.packageName))
    }

    @Test
    fun fillsUnlocksAndSaves() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        val target = InstrumentationRegistry.getInstrumentation().context.packageName
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Code login", false),
                        FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                        FieldValue("urls", "androidapp://$target", false),
                    ),
                    null,
                )
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Form login", false),
                        FieldValue("username", "robot", false),
                        FieldValue("password", "s3cret-pass", true),
                        FieldValue("urls", "androidapp://$target", false),
                    ),
                    null,
                )
            }

            form()
            field("Username").click()
            pick("Form login").click()
            filled("robot/s3cret-pass//")
            leave()

            form("password")
            field("Password").click()
            pick("Form login").click()
            filled("/s3cret-pass//")
            leave()

            form("code")
            field("Verification code").click()
            pick("Code login").click()
            device.wait(Until.findObject(By.text(java.util.regex.Pattern.compile("""filled: //\d{6}/"""))), 10_000)
                ?: error("the code was not filled")
            leave()

            app.vault.lock()
            form()
            field("Username").click()
            pick("Form login").click()
            pick("Master password")
            val field = device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no password field")
            field.click()
            shell("input text ${password!!.replace(" ", "%s")}")
            pick("Unlock").click()
            filled("robot/s3cret-pass//")
            leave()

            form()
            field("Username").click()
            pick("Pick another login")
            field("Username").text = "newbie@example.com"
            field("Password").click()
            field("Password").text = "fresh-pass-1"
            filled("newbie@example.com/fresh-pass-1//")
            pick("Sign in").click()
            device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click()
                ?: error("the save prompt did not appear")
            device.wait(Until.findObject(By.text(app.getString(R.string.autofill_change))), 15_000)
                ?: error("the saved confirmation did not appear")
            val deadline = System.currentTimeMillis() + 15_000
            while (app.vault.entries.value.none { it.username == "newbie@example.com" }) {
                assertTrue("the new login was not saved", System.currentTimeMillis() < deadline)
                Thread.sleep(200)
            }
            device.pressBack()

            form("username,password,confirm")
            field("Username").text = "signup@example.com"
            field("Password").click()
            pick("Strong password").click()
            val made = password("signup@example.com/")
            filled("signup@example.com/$made///$made")
            waitFor("the generated password is kept safely") { app.generated.load().any { it.password == made } }
            assertTrue("no save sheet before submit", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
            pick("Sign in").click()
            confirmAfterSubmit(login = "signup@example.com")
            waitFor("the generated password is saved as a login after submit") {
                app.vault.entries.value.firstOrNull { it.username == "signup@example.com" }?.let { secret(it.id) == made } == true
            }
            waitFor("a saved password leaves the history") { app.generated.load().none { it.password == made } }
            leave()

            form("username,current,password,confirm")
            field("Current password").click()
            pick("Form login").click()
            filled("robot/// current=s3cret-pass")
            field("New password").click()
            pick("Strong password").click()
            val changed = password("robot/")
            filled("robot/$changed///$changed current=s3cret-pass")
            assertTrue("no save sheet before submit", !device.wait(Until.hasObject(By.text("Update").pkg(app.packageName)), 800))
            pick("Sign in").click()
            confirmAfterSubmit()
            waitFor("the login got the new password instead of a duplicate") {
                secret(app.vault.entries.value.first { it.title == "Form login" }.id) == changed
            }
            assertEquals("no duplicate login", 1, app.vault.entries.value.count { it.title == "Form login" })
            leave()
        } finally {
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }

    @Test
    fun aFieldTheAppTurnsIntoACodeFieldGetsTheCodeAndAHeldLoginFillsOneField() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        val target = InstrumentationRegistry.getInstrumentation().context.packageName
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Team chat", false),
                        FieldValue("username", "robot@chat.test", false),
                        FieldValue("password", "chat-pass-9", true),
                        FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                        FieldValue("urls", "androidapp://$target", false),
                    ),
                    null,
                )
            }

            form("username,password,morph")
            field("Username").click()
            pick("robot@chat.test · Username, password")
            pick("Team chat").click()
            filled("robot@chat.test/chat-pass-9//")
            pick("Sign in").click()
            filled("/chat-pass-9//")
            dismiss()
            field("Password").click()
            dismiss()
            field("Verification code").click()
            pick("Team chat").click()
            pick("What goes in this field?")
            pick("One-time code").click()
            device.wait(Until.findObject(By.text(java.util.regex.Pattern.compile("""filled: \d{6}/chat-pass-9//"""))), 10_000)
                ?: error("the field that became a code field did not get the code")
            leave()

            form("username,password")
            field("Username").click()
            pick("Pick another login").click()
            clearClipboard()
            holdAndSlide(pick("Team chat").visibleCenter) { pick("Password").visibleCenter }
            filled("chat-pass-9///")
            app.startActivity(Intent(app, QuickActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            waitFor("the one-time code is on the clipboard after its password was filled") { clipboard()?.matches(Regex("""\d{6}""")) == true }
            device.pressBack()
            leave()

            form("username,password")
            field("Password").click()
            pick("Pick another login").click()
            val held = pick("Team chat").visibleCenter
            holdAndSlide(held) {
                pick("Username")
                held
            }
            assertTrue("letting go away from the menu closes it", device.wait(Until.gone(By.text("Username")), 5_000))
            assertTrue("and fills nothing, the picker stays open", device.hasObject(By.text("Pick another login").pkg(app.packageName)) || device.hasObject(By.text("Team chat")))
            holdAndSlide(pick("Team chat").visibleCenter) { pick("Username").visibleCenter }
            filled("/robot@chat.test//")
            leave()

            form("dialer")
            field("Dial").click()
            assertTrue("a bare phone number field, like a dialer, is no login", !device.wait(Until.hasObject(By.text("Pick another login")), 3_000))
            leave()
            form("dialer,password")
            field("Dial").click()
            assertTrue("a dialer next to a password gets no suggestion itself", !device.wait(Until.hasObject(By.text("Pick another login")), 3_000))
            field("Password").click()
            pick("Team chat")
            dismiss()
            leave()

            form("contact,username")
            field("Username").click()
            assertTrue("a contact with a name, a phone and an email is no login", !device.wait(Until.hasObject(By.text("Pick another login")), 3_000))
            leave()
            form("contact,username,password")
            field("Username").click()
            pick("Team chat")
            dismiss()
            leave()
        } finally {
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }

    @Test
    fun aSignInSpreadOverScreensSavesTheEmailFromTheFirstOne() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        val target = InstrumentationRegistry.getInstrumentation().context.packageName
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
            }
            form("username", next = "password,confirm")
            field("Username").text = "multi@example.com"
            dismiss()
            pick("Sign in").click()

            field("Password").text = "Multi-screen-pass-7"
            dismiss()
            field("Repeat password").text = "Multi-screen-pass-7"
            dismiss()
            pick("Sign in").click()
            device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click() ?: error("the save prompt did not appear")
            device.wait(Until.findObject(By.text(app.getString(R.string.autofill_change))), 15_000)
                ?: error("the saved confirmation did not appear")
            waitFor("the login is saved with the email typed a screen earlier") {
                app.vault.entries.value.firstOrNull { it.username == "multi@example.com" }?.let { secret(it.id) == "Multi-screen-pass-7" } == true
            }
            repeat(MAX_SCREENS) { if (device.hasObject(By.textStartsWith("filled:"))) device.pressBack() }
            assertTrue("both screens of the form are closed", device.wait(Until.gone(By.textStartsWith("filled:")), 5_000))
        } finally {
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }

    @Test
    fun smsCodesFillFieldsAndDigitBoxesWithoutUnlocking() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        val target = InstrumentationRegistry.getInstrumentation().context.packageName
        shell("pm grant ${app.packageName} android.permission.RECEIVE_SMS")
        shell("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        val notifications = app.getSystemService(NotificationManager::class.java)
        fun codeNotification() = notifications.activeNotifications.firstOrNull {
            it.notification.extras.getString(Notification.EXTRA_TITLE) == "Code from Bank"
        }
        fun posted(): StatusBarNotification {
            val deadline = System.currentTimeMillis() + 5_000
            while (true) {
                codeNotification()?.let { return it }
                assertTrue("the copy notification is shown", System.currentTimeMillis() < deadline)
                Thread.sleep(100)
            }
        }
        try {
            app.vault.lock()
            runBlocking {
                app.settings.setSmsCodes(false)
                assertNull(SmsReceiver.receive(app, "Bank", "Код подтверждения: 111111"))
                app.settings.setSmsCodes(true)
                app.settings.setSmsNotification(true)
                assertNull(SmsReceiver.receive(app, "Bank", "Списание 1500 р. Баланс 23000 р."))
                assertEquals("482913", SmsReceiver.receive(app, "Bank", "Код подтверждения: 482913. Никому не сообщайте")?.code)
            }
            assertEquals(Stage.Locked, app.vault.stage.value)
            assertTrue("the notification hides the code", posted().notification.extras.getCharSequence(Notification.EXTRA_TEXT)?.contains("482913") == false)

            form("code")
            field("Verification code").click()
            pick("Code from SMS").click()
            filled("//482913/")
            val seen = Diagnostics.records().filter { it.area == "autofill" && "LoginFormActivity" in it.message }
            assertTrue("the log describes the form", seen.isNotEmpty())
            assertTrue("the log never quotes what another app shows: ${seen.first().message}", seen.none { "filled:" in it.message || "Verification code" in it.message })
            leave()

            form("boxes")
            (device.wait(Until.findObject(By.desc("Digit 1")), 10_000) ?: error("no digit boxes")).click()
            pick("Waiting for the message").click()
            pick("Master password")
            val unlock = device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no password field")
            unlock.click()
            shell("input text ${password!!.replace(" ", "%s")}")
            pick("Unlock").click()
            device.wait(Until.findObject(By.text(app.getString(R.string.autofill_waiting_for_sms))), 10_000)
                ?: error("the waiting sheet did not open after unlocking")
            assertTrue("a used code is not offered again", device.findObject(By.textContains("6 digits")) == null)
            device.pressBack()
            leave()
            val closing = System.currentTimeMillis() + 5_000
            while (codeNotification() != null) {
                assertTrue("filling the code closes its notification", System.currentTimeMillis() < closing)
                Thread.sleep(100)
            }

            assertEquals("517204", runBlocking { SmsReceiver.receive(app, "Bank", "Ваш код 517204") }?.code)
            form("boxes")
            (device.wait(Until.findObject(By.desc("Digit 1")), 10_000) ?: error("no digit boxes")).click()
            pick("Code from SMS").click()
            filled("///517204")
            leave()

            assertEquals("6622", runBlocking { SmsReceiver.receive(app, "Avito", "Код для входа в Авито: 6622") }?.code)
            form("pin")
            field("PIN").click()
            pick("Code from SMS").click()
            filled("/6622//")
            pick("Sign in").click()
            assertTrue("a code is never offered as a new password", device.wait(Until.findObject(By.textContains("Save")), 4_000) == null)
            device.pressBack()

            CodeNotifications.show(app, SmsCode("731905", "Bank", System.currentTimeMillis()))
            posted().notification.contentIntent.send()
            val deadline = System.currentTimeMillis() + 5_000
            while (codeNotification() != null) {
                assertTrue("copying dismisses the notification", System.currentTimeMillis() < deadline)
                Thread.sleep(100)
            }
        } finally {
            notifications.cancelAll()
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }
}
