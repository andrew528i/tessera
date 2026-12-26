package dev.panzer.tessera

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.content.ClipboardManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.CodeListener
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.data.Stage
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class CodeNotificationsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val testContext = instrumentation.context
    private val target = testContext.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""
    private var savedListeners = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun waitFor(what: String, millis: Long = 15_000, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + millis
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun journal(): List<String> =
        File(app.getExternalFilesDir(null), "logs/tessera.log").takeIf(File::exists)?.readLines().orEmpty()

    private fun form(fields: String) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun page(name: String) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        device.wait(Until.gone(By.text("No thanks")), 5_000)
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.WebFormActivity --es page $name")
        device.wait(Until.findObject(By.text("web: nothing yet")), 20_000)
            ?: error("the page did not open, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000)
            ?: error("the form does not show $expected, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun clipboard(): String? {
        var text: String? = null
        instrumentation.runOnMainSync {
            text = app.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
        }
        return text
    }

    private fun clearClipboard() = instrumentation.runOnMainSync { app.getSystemService(ClipboardManager::class.java).clearPrimaryClip() }

    private fun post(app: String, title: String, text: String, id: Int) {
        TestNotifications.post(this.app, app, title, text, id)
    }

    private fun activeCode(source: String): android.service.notification.StatusBarNotification? =
        app.getSystemService(NotificationManager::class.java).activeNotifications.firstOrNull {
            it.notification.extras.getString(Notification.EXTRA_TITLE) == "Code from $source"
        }

    @Before
    fun prepare() {
        assumeTrue("codes from notifications are only in the full build", BuildConfig.NOTIFICATION_CODES)
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        shell("pm grant ${app.packageName} android.permission.RECEIVE_SMS")
        shell("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        shell("pm grant ${testContext.packageName} android.permission.POST_NOTIFICATIONS")
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
        savedListeners = shell("settings get secure enabled_notification_listeners").trim()
        shell("appops set ${app.packageName} RECEIVE_SENSITIVE_NOTIFICATIONS allow")
        val component = "${app.packageName}/dev.panzer.tessera.data.CodeListener"
        shell("cmd notification allow_listener $component")
        waitFor("the notification listener connects") { CodeListener.allowed(app) && CodeListener.connected }
        SmsCodes.fresh().forEach { SmsCodes.markUsed(it.code) }
        clearClipboard()
    }

    @org.junit.After
    fun leaveClean() {
        val component = "${app.packageName}/dev.panzer.tessera.data.CodeListener"
        shell("cmd notification disallow_listener $component")
        shell("appops set ${app.packageName} RECEIVE_SENSITIVE_NOTIFICATIONS default")
        if (savedListeners.isNotEmpty() && savedListeners != "null") {
            shell("settings put secure enabled_notification_listeners $savedListeners")
        } else {
            shell("settings delete secure enabled_notification_listeners")
        }
        app.getSystemService(NotificationManager::class.java).cancelAll()
        TestNotifications.cancel(app, 8101)
        TestNotifications.cancel(app, 8102)
        TestNotifications.cancel(app, 8103)
        TestNotifications.cancel(app, 8104)
        TestNotifications.cancel(app, 8105)
        TestNotifications.cancel(app, 8106)
        shell("settings delete secure autofill_service")
        shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun aMailCodeIsOfferedOnTheFieldAndInAQuietNotification() {
        val before = journal().size
        post("Gmail", "Zoom", "Zoom verification code\n\n734250 is your verification code. This code is valid for 10 minutes.", 8101)
        waitFor("the notification code is kept") { SmsCodes.offered().any { it.code == "734250" && it.app == "Gmail" } }
        waitFor("the quiet notification is shown") { activeCode("Gmail") != null }
        val shown = activeCode("Gmail")!!
        assertEquals("Code from Gmail", shown.notification.extras.getString(Notification.EXTRA_TITLE))
        assertEquals("Tap to copy it", shown.notification.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString())
        assertEquals("Copy", shown.notification.actions?.firstOrNull()?.title?.toString())
        assertTrue("the public notification hides the code", shown.notification.publicVersion?.extras?.getString(Notification.EXTRA_TITLE) == "Code from Gmail")
        val fresh = journal().drop(before)
        assertTrue("the journal says a code arrived from Gmail: $fresh", fresh.any { it.contains("a code arrived from Gmail") })
        assertTrue("the journal keeps the code out", fresh.none { it.contains("734250") })

        form("code")
        device.wait(Until.findObject(By.hint("Verification code")), 15_000) ?: error("no verification code field")
        device.findObject(By.hint("Verification code")).click()
        val mailChip = pick("Code 734250")
        assertTrue("the chip says where the code came from", device.hasObject(By.text("from Gmail")))
        mailChip.click()
        filled("//734250/")
        device.pressBack()
        device.pressBack()

        shell("am start -W -n ${app.packageName}/dev.panzer.tessera.ui.MainActivity")
        clearClipboard()
        post("Proton Mail", "Atlassian", "Your verification code is 482913. Enter it to finish signing in.", 8102)
        waitFor("the second mail code is kept") { SmsCodes.offered().any { it.code == "482913" && it.app == "Proton Mail" } }
        waitFor("the copy notification is shown") { activeCode("Proton Mail") != null }
        val copy = activeCode("Proton Mail")!!
        assertEquals("Code from Proton Mail", copy.notification.extras.getString(Notification.EXTRA_TITLE))
        copy.notification.contentIntent.send()
        waitFor("copying puts the code on the clipboard") { clipboard() == "482913" }
        waitFor("copying closes the notification") { activeCode("Proton Mail") == null }
    }

    @Test
    fun splitCodeBoxesTakeOneCharacterPerBoxFromSmsAndMail() {
        assertEquals("517204", runBlocking { SmsReceiver.receive(app, "Bank", "Код подтверждения: 517204") }?.code)
        form("boxes")
        (device.wait(Until.findObject(By.desc("Digit 1")), 10_000) ?: error("no digit boxes")).click()
        pick("Code from SMS").click()
        filled("///517204")
        device.pressBack()
        device.pressBack()

        post("Gmail", "Zoom", "Zoom verification code\n734250 is your verification code", 8103)
        waitFor("the Zoom mail code is kept") { SmsCodes.offered().any { it.code == "734250" } }
        form("boxes,zoom")
        (device.wait(Until.findObject(By.desc("Enter your PIN code")), 10_000) ?: error("no Zoom boxes")).click()
        pick("Code 734250").click()
        filled("///734250")
        device.pressBack()
        device.pressBack()

        post("Gmail", "Booking.com", "MGNWCQ is your verification code", 8104)
        waitFor("the Booking mail code is kept") { SmsCodes.offered().any { it.code == "MGNWCQ" } }
        page("booking")
        device.wait(Until.findObject(By.hint("Enter verification code character 1 of 6")), 15_000)?.click()
            ?: error("no Booking code boxes")
        pick("Code MGNWCQ").click()
        waitFor("Booking boxes get every character") { device.hasObject(By.text("web: code_0=M code_1=G code_2=N code_3=W code_4=C code_5=Q")) }
        device.pressBack()

        post("Gmail", "Atlassian", "Your verification code is ATL482. Enter it to finish signing in.", 8105)
        waitFor("the Atlassian mail code is kept") { SmsCodes.offered().any { it.code == "ATL482" } }
        page("atlassian")
        device.wait(Until.findObject(By.hint("Please enter OTP character 1")), 15_000)?.click()
            ?: error("no Atlassian code boxes")
        pick("Code ATL482").click()
        waitFor("Atlassian boxes get every character") { device.hasObject(By.text("web: otp1=A otp2=T otp3=L otp4=4 otp5=8 otp6=2")) }
        device.pressBack()

        post("Gmail", "Docker", "DCK739 is your verification code", 8106)
        waitFor("the Docker mail code is kept") { SmsCodes.offered().any { it.code == "DCK739" } }
        page("docker")
        device.findObjects(By.clazz("android.widget.EditText")).firstOrNull()?.click() ?: error("no Docker code boxes")
        pick("Code DCK739").click()
        waitFor("Docker boxes get every character") { device.hasObject(By.text("web: code.0.code=D code.1.code=C code.2.code=K code.3.code=7 code.4.code=3 code.5.code=9")) }
        device.pressBack()
    }
}
