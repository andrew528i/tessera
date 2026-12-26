package dev.panzer.tessera

import android.os.SystemClock
import android.view.accessibility.AccessibilityEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Stage
import java.util.Collections
import java.util.regex.Pattern
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class HiddenChipTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val ordinary = "correct horse battery"
    private val hidden = "quiet hidden battery"
    private val empty = "filled: ///"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun open(password: String) = runBlocking {
        app.vault.lock()
        app.vault.unlock(password)
        app.vault.enter()
    }

    @Before
    fun prepare() {
        assumeTrue("needs a freshly installed app, run make check", InstrumentationRegistry.getArguments().getString("fresh") != null)
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) {
                app.vault.unlock(ordinary)
                app.vault.reset(ordinary)
            }
            app.vault.createVault(ordinary, "chip test", hidden)
        }
        open(hidden)
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", "Quiet login", false), FieldValue("username", "quietuser", false), FieldValue("password", "quietpass", true), FieldValue("urls", "androidapp://$target", false)),
                null,
            )
            app.vault.create(
                Kind.CARD,
                listOf(FieldValue("title", "Quiet card", false), FieldValue("card.number", "4111 1111 1111 1111", true), FieldValue("card.expiry", "08/29", false), FieldValue("card.cvv", "123", true)),
                null,
            )
        }
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
        RecentLogins.forget(Target(null, target))
        if (app.vault.stage.value == Stage.Unpaired) return
        open(ordinary)
        runBlocking { app.vault.reset(ordinary) }
    }

    private fun chip(fields: String, hint: String, title: String): UiObject2 {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        assertNotNull("the form starts empty", device.wait(Until.findObject(By.textStartsWith(empty)), 10_000))
        (settled(device, By.hint(hint)) ?: error("no \"$hint\" field")).click()
        return settled(device, By.text(Pattern.compile("(Fill again: )?" + Pattern.quote(title)))) ?: error("no \"$title\" is offered")
    }

    private fun unlock(password: String) {
        val field = settled(device, By.clazz("android.widget.EditText").pkg(app.packageName))
        assertNotNull("the master password is asked", field)
        field!!.click()
        shell("input text ${password.replace(" ", "%s")}")
        (device.wait(Until.findObject(By.text(app.getString(R.string.unlock_button)).pkg(app.packageName).enabled(true)), 10_000) ?: error("no way to unlock")).click()
    }

    private fun echo(): String = device.findObject(By.textStartsWith("filled:"))?.text.orEmpty()

    private fun filled(start: String): Boolean = device.wait(Until.hasObject(By.textStartsWith(start)), 15_000) == true

    private fun said(work: () -> Unit): List<String> {
        val heard = Collections.synchronizedList(mutableListOf<String>())
        instrumentation.uiAutomation.setOnAccessibilityEventListener { event ->
            if (event.eventType == AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED && event.packageName == app.packageName) heard += event.text.joinToString()
        }
        try {
            work()
        } finally {
            instrumentation.uiAutomation.setOnAccessibilityEventListener(null)
        }
        return heard.toList()
    }

    private fun worthNothingOnceLocked(fields: String, hint: String, title: String, expected: String) {
        val offered = chip(fields, hint, title)
        val started = SystemClock.uptimeMillis()
        offered.click()
        assertTrue("an open hidden space fills with one tap", filled(expected))
        println("$title: ${SystemClock.uptimeMillis() - started} ms from the tap to the filled form")
        device.pressBack()

        val stale = chip(fields, hint, title)
        instrumentation.runOnMainSync { app.vault.lock() }
        val before = echo()
        val words = said {
            stale.click()
            unlock(ordinary)
            assertTrue("the sheet closes", device.wait(Until.gone(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000))
            Thread.sleep(2_000)
        }
        assertEquals("the ordinary password fills nothing", before, echo())
        assertEquals("and nothing is said about an entry", emptyList<String>(), words)
        device.pressBack()

        open(hidden)
        val again = chip(fields, hint, title)
        instrumentation.runOnMainSync { app.vault.lock() }
        again.click()
        unlock(hidden)
        assertTrue("the hidden password fills", filled(expected))
        device.pressBack()
    }

    @Test
    fun aLoginOfAHiddenSpaceIsNotHandedToAndroid() = worthNothingOnceLocked("username,password", "Username", "Quiet login", "filled: quietuser/quietpass//")

    @Test
    fun aCardOfAHiddenSpaceIsNotHandedToAndroid() = worthNothingOnceLocked("cardhints", "Card number", "Quiet card", "filled: /// card=4111111111111111")
}
