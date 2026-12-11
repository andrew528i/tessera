package dev.panzer.tessera

import android.app.Notification
import android.app.NotificationManager
import android.service.notification.StatusBarNotification
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.SmsCode
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class AutofillFlowTest {
    private val arguments = InstrumentationRegistry.getArguments()

    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun form(fields: String = "username,password") {
        shell("am start -W -n ${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000) ?: error("the login form did not open")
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

    private fun leave() {
        device.pressBack()
        device.pressBack()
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
            device.wait(Until.findObject(By.textContains("Save")), 15_000)?.let { prompt ->
                device.findObjects(By.clazz("android.widget.Button")).firstOrNull { it.text.equals("Save", ignoreCase = true) }?.click()
                    ?: prompt.click()
            } ?: error("the save prompt did not appear")
            val deadline = System.currentTimeMillis() + 15_000
            while (app.vault.entries.value.none { it.username == "newbie@example.com" }) {
                assertTrue("the new login was not saved", System.currentTimeMillis() < deadline)
                Thread.sleep(200)
            }
            device.pressBack()

            form("username,password,confirm")
            field("Password").click()
            pick("Strong password").click()
            pick("Use this password").click()
            val madeBy = System.currentTimeMillis() + 15_000
            var made = app.generated.load().firstOrNull { it.packageName == target }
            while (made == null) {
                assertTrue("the generated password is not in the history", System.currentTimeMillis() < madeBy)
                Thread.sleep(200)
                made = app.generated.load().firstOrNull { it.packageName == target }
            }
            filled("/${made.password}///${made.password}")
            leave()
            app.generated.remove(made.id)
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
            leave()

            form("boxes")
            (device.wait(Until.findObject(By.desc("Digit 1")), 10_000) ?: error("no digit boxes")).click()
            assertTrue("a used code is not offered again", device.wait(Until.findObject(By.text("Code from SMS")), 3_000) == null)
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
