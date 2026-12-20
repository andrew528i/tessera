package dev.panzer.tessera

import android.content.res.Configuration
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
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class Integration5rResetShotsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/integration-5r-shots/android/$language"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun visibleTexts(): String =
        device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")

    private fun onScreen(bounds: android.graphics.Rect?): Boolean =
        bounds != null && bounds.width() > 0 && bounds.height() > 0 && bounds.centerX() >= 0 && bounds.centerY() >= 0 && bounds.centerX() < device.displayWidth && bounds.centerY() < device.displayHeight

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

    private fun field(hint: String): UiObject2 = stable(By.hint(hint), "no \"$hint\" field")

    private fun pick(text: String): UiObject2 = stable(By.text(text), "no \"$text\" on screen")

    private fun dismiss() {
        if (device.wait(Until.hasObject(By.text("Pick another login")), 2_000)) device.pressBack()
    }

    private fun holds(hint: String, text: String): Boolean {
        val shown = runCatching { device.findObject(By.hint(hint))?.text }.getOrNull()
        return shown == text || runCatching { device.findObject(By.textStartsWith("filled:"))?.text }.getOrNull()?.contains(text) == true
    }

    private fun type(hint: String, text: String) {
        for (attempt in 1..4) {
            val node = field(hint)
            node.click()
            dismiss()
            node.text = text
            if (holds(hint, text)) return
            shell("input text $text")
            val until = System.currentTimeMillis() + 2_000
            while (System.currentTimeMillis() < until) {
                if (holds(hint, text)) return
                Thread.sleep(100)
            }
        }
        assertTrue("the \"$hint\" field holds \"$text\", visible: " + visibleTexts(), false)
    }

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun form(fields: String) {
        shell("am force-stop $target")
        Thread.sleep(300)
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, ${device.currentPackageName} shows: " + visibleTexts())
    }

    private fun offerSave() {
        stable(By.res("android", "autofill_save_yes"), "the save prompt did not appear").click()
    }

    private fun saveSheet(): UiObject2 {
        val confirm = app.getString(R.string.autofill_save_confirm)
        val update = app.getString(R.string.autofill_save_update)
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val node = device.findObject(By.text(confirm).pkg(app.packageName)) ?: device.findObject(By.text(update).pkg(app.packageName))
            if (node != null && onScreen(node.visibleBounds)) return node
            assertTrue("the save sheet did not appear, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun confirmation() {
        val change = app.getString(R.string.autofill_change)
        val undo = app.getString(R.string.autofill_undo)
        val deadline = System.currentTimeMillis() + 15_000
        while (device.findObject(By.text(change).pkg(app.packageName)) == null || device.findObject(By.text(undo).pkg(app.packageName)) == null) {
            assertTrue("the saved confirmation did not appear, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun capture(folder: String, name: String) {
        Thread.sleep(500)
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((app.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        Thread.sleep(400)
    }

    private fun secret(id: String): String? = runBlocking { app.vault.item(id) }.fields.firstOrNull { it.name == "password" }?.value

    private fun login(title: String, username: String, password: String): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", title, false),
                FieldValue("username", username, false),
                FieldValue("password", password, true),
                FieldValue("urls", "androidapp://$target", false),
            ),
            null,
        )
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "reset shots") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.reload()
            app.vault.entries.value.filter { entry -> entry.urls.any { it.contains(target) } }.forEach { entry -> runCatching { app.vault.purge(entry.id) } }
        }
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        shell("am force-stop $target")
        RecentLogins.forget(Target(null, target))
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
        runBlocking { runCatching { app.settings.setTheme(ThemeMode.SYSTEM) } }
    }

    @Test
    fun captureThePasswordOnlyResetWithOneLoginAndWithSeveralInBothThemes() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            device.executeShellCommand("mkdir -p $root/$folder")
            val suffix = if (mode == ThemeMode.LIGHT) "1" else "2"

            val one = login("Atlassian", "tigardrew+bitbucket@gmail.com", "old-reset-pass-$suffix")
            form("password")
            type("Password", "new-reset-pass-$suffix")
            pick("Sign in").click()
            offerSave()
            confirmation()
            capture(folder, "reset-one-confirmation")
            val texts = visibleTexts()
            assertTrue("the confirmation says the password was updated: $texts", texts.contains(app.getString(R.string.autofill_updated_title)))
            assertTrue("the confirmation names the entry and login: $texts", texts.contains(app.getString(R.string.autofill_outcome_pair, "Atlassian", "tigardrew+bitbucket@gmail.com")))
            assertTrue("the confirmation says where the old password went: $texts", texts.contains(app.getString(R.string.autofill_history_hint)))
            waitFor("the only login is updated in place") { secret(one) == "new-reset-pass-$suffix" }
            device.pressBack()
            Thread.sleep(300)
            shell("am force-stop $target")
            Thread.sleep(300)
            runBlocking { app.vault.purge(one) }

            val a = login("Atlassian", "first@example.com", "first-old-pass-$suffix")
            val b = login("Atlassian work", "second@example.com", "second-old-pass-$suffix")
            form("password")
            type("Password", "both-new-pass-$suffix")
            pick("Sign in").click()
            offerSave()
            saveSheet()
            val first = device.wait(Until.findObject(By.text(app.getString(R.string.autofill_picker_update, "Atlassian"))), 15_000)
                ?: error("the picker does not ask for Atlassian, visible: " + visibleTexts())
            val second = device.wait(Until.findObject(By.text(app.getString(R.string.autofill_picker_update, "Atlassian work"))), 15_000)
                ?: error("the picker does not ask for Atlassian work, visible: " + visibleTexts())
            assertTrue("the picker asks which login", onScreen(first.visibleBounds) && onScreen(second.visibleBounds))
            assertTrue("a password-only reset never offers a new login without a username", device.findObject(By.text(app.getString(R.string.autofill_destination_new))) == null)
            capture(folder, "reset-two-picker")
            device.pressBack()
            Thread.sleep(300)
            shell("am force-stop $target")
            Thread.sleep(300)
            runBlocking {
                app.vault.purge(a)
                app.vault.purge(b)
            }
        }
    }
}
