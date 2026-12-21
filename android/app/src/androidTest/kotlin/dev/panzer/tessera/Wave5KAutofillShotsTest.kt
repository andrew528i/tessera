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
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class Wave5KAutofillShotsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/wave-5-k-shots/$language"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).mapNotNull { it.text }.joinToString(", "))

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).mapNotNull { it.text }.joinToString(", "))

    private fun type(hint: String, text: String) {
        field(hint).click()
        if (device.wait(Until.hasObject(By.text("Pick another login")), 1_200)) device.pressBack()
        shell("input text $text")
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((app.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        Thread.sleep(500)
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill shots") }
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
        runBlocking {
            app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
            app.vault.groups.value.filter { it.name.startsWith("A2 ") }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
            listOf("Work", "Personal").forEach { name -> if (app.vault.groups.value.none { it.name == name }) app.vault.createGroup(name) }
            app.vault.keepGenerated("qesZi4-vywjeq-gedgex", "github.com", null, "alex.morgan")
        }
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
    fun captureTheAutofillSavedConfirmation() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            val secret = if (mode == ThemeMode.LIGHT) "correct-horse-42" else "correct-horse-43"
            shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields username,password")
            device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
                ?: error("the login form did not open")
            type("Username", "alex.morgan")
            type("Password", secret)
            pick("Sign in").click()
            val prompt = device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)
                ?: error("the save prompt did not appear, visible: " + device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.joinToString(", "))
            prompt.click()
            val change = app.getString(R.string.autofill_change)
            val deadline = System.currentTimeMillis() + 15_000
            while (device.findObject(By.text(change).pkg(app.packageName)) == null) {
                assertTrue("the saved confirmation did not appear, visible: " + device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.joinToString(", "), System.currentTimeMillis() < deadline)
                Thread.sleep(100)
            }
            Thread.sleep(500)
            shell("mkdir -p $root/$folder")
            shell("screencap -p $root/$folder/14-autofill-confirmation.png")
            device.findObject(By.text(change).pkg(app.packageName))?.click()
            val save = app.getString(R.string.autofill_save_confirm)
            val update = app.getString(R.string.autofill_save_update)
            val shown = System.currentTimeMillis() + 15_000
            while (device.findObject(By.text(save).pkg(app.packageName)) == null && device.findObject(By.text(update).pkg(app.packageName)) == null) {
                assertTrue("the save sheet did not appear", System.currentTimeMillis() < shown)
                Thread.sleep(100)
            }
            Thread.sleep(500)
            shell("screencap -p $root/$folder/15-autofill-save-sheet.png")
            device.pressBack()
            Thread.sleep(400)
            shell("am force-stop $target")
            Thread.sleep(300)
        }
    }
}
