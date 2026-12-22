package dev.panzer.tessera

import android.content.res.Configuration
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
import java.util.Locale
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class Wave6A2SaveShotsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val root = "/sdcard/Download/wave-6-a2-fix-shots"
    private var previousService = ""
    private var previousLocales = ""
    private var generatedBefore: Set<String> = emptySet()

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun localized(locale: String, id: Int, vararg args: Any): String {
        val config = Configuration(app.resources.configuration).apply { setLocale(Locale.forLanguageTag(locale)) }
        return app.createConfigurationContext(config).getString(id, *args)
    }

    private fun clearAnr() {
        val wait = device.findObject(By.text("Wait"))
        if (wait != null && onScreen(wait)) {
            wait.click()
            Thread.sleep(500)
        }
    }

    private fun field(hint: String): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            clearAnr()
            val node = device.findObject(By.hint(hint))
            if (node != null) return node
            assertTrue("no \"$hint\" field, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun pick(text: String): UiObject2 {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            clearAnr()
            val node = device.findObject(By.text(text))
            if (node != null) return node
            assertTrue("no \"$text\" on screen, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun visibleTexts(): String =
        device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")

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

    private fun type(hint: String, text: String) {
        tap { field(hint) }
        if (device.wait(Until.hasObject(By.text("Pick another login")), 1_200)) device.pressBack()
        shell("input text $text")
        Thread.sleep(300)
        if (keyboardShown()) device.pressBack()
        Thread.sleep(300)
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

    private fun keyboardShown(): Boolean =
        shell("dumpsys input_method").lineSequence().any { it.contains("mInputShown=true") }

    private fun onScreen(node: UiObject2?): Boolean {
        val bounds = node?.visibleBounds ?: return false
        return bounds.width() > 0 && bounds.height() > 0 && bounds.centerX() >= 0 && bounds.centerY() >= 0 && bounds.centerX() < device.displayWidth && bounds.centerY() < device.displayHeight
    }

    private fun onScreen(text: String): UiObject2? =
        device.findObjects(By.text(text).pkg(app.packageName)).firstOrNull { onScreen(it) }

    private fun capture(folder: String, name: String) {
        Thread.sleep(400)
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    private fun openSaveSheet(locale: String, secret: String): UiObject2 {
        val startForm = "am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields username,password"
        shell(startForm)
        val opened = System.currentTimeMillis() + 20_000
        while (device.findObject(By.hint("Username")) == null) {
            val wait = device.findObject(By.text("Wait"))
            val close = device.findObject(By.text("Close app"))
            if (wait != null && onScreen(wait)) wait.click()
            else if (close != null && onScreen(close)) {
                close.click()
                Thread.sleep(500)
                shell(startForm)
            }
            assertTrue("the login form did not open, visible: " + visibleTexts(), System.currentTimeMillis() < opened)
            Thread.sleep(200)
        }
        type("Username", "alex.morgan")
        type("Password", secret)
        tap { pick("Sign in") }
        val prompt = device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000) ?: error("the save prompt did not appear")
        tap { prompt }
        val change = localized(locale, R.string.autofill_change)
        val deadline = System.currentTimeMillis() + 15_000
        while (runCatching { device.findObject(By.text(change).pkg(app.packageName)) }.getOrNull() == null) {
            assertTrue("the saved confirmation did not appear, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        tap { pick(change) }
        val save = device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000)
            ?: error("the save sheet did not appear, visible: " + visibleTexts())
        Thread.sleep(500)
        return save
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "save shots") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
            previousService = shell("settings get secure autofill_service").trim()
            previousLocales = shell("cmd locale get-app-locales ${app.packageName}").trim().substringAfter("are [", "").substringBeforeLast("]")
            generatedBefore = app.generated.load().map { it.id }.toSet()
            app.vault.keepGenerated("qesZi4-vywjeq-gedgex", "github.com", null, "alex.morgan")
        }
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        shell("settings put secure show_ime_with_hard_keyboard 1")
        shell("wm size 720x1280")
        shell("wm density 320")
        Thread.sleep(800)
    }

    @After
    fun restore() {
        shell("wm size reset")
        shell("wm density reset")
        shell("cmd locale set-app-locales ${app.packageName} --locales \"$previousLocales\"")
        shell("settings put secure show_ime_with_hard_keyboard 0")
        shell("am force-stop $target")
        RecentLogins.forget(Target(null, target))
        if (previousService.isEmpty() || previousService == "null") shell("settings delete secure autofill_service")
        else shell("settings put secure autofill_service $previousService")
        runBlocking {
            app.generated.load().filter { it.id !in generatedBefore }.forEach { runCatching { app.vault.forgetGenerated(it.id) } }
            runCatching { app.settings.setTheme(ThemeMode.SYSTEM) }
        }
    }

    @Test
    fun captureTheSaveSheetWithTheKeyboardAndTheRecentListOnASmallPhoneInRussianAndGerman() {
        for ((locale, language) in listOf("ru" to "ru", "de" to "de")) {
            shell("cmd locale set-app-locales ${app.packageName} --locales $locale")
            Thread.sleep(1_000)
            for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                setTheme(mode)
                val field = openSaveSheet(locale, "shot-$language-$folder")
                tap { field }
                val ime = System.currentTimeMillis() + 5_000
                while (!keyboardShown()) {
                    assertTrue("the keyboard did not open", System.currentTimeMillis() < ime)
                    Thread.sleep(200)
                }
                capture("$language/$folder", "01-save-sheet-keyboard")
                val width = device.displayWidth
                val height = device.displayHeight
                device.swipe(width / 2, height * 5 / 12, width / 2, height * 2 / 12, 24)
                Thread.sleep(400)
                capture("$language/$folder", "02-save-sheet-keyboard-scrolled")
                val save = localized(locale, R.string.autofill_save_confirm)
                val update = localized(locale, R.string.autofill_save_update)
                val deadline = System.currentTimeMillis() + 5_000
                while (onScreen(save) == null && onScreen(update) == null && System.currentTimeMillis() < deadline) {
                    device.swipe(width / 2, height * 5 / 12, width / 2, height * 2 / 12, 24)
                    Thread.sleep(300)
                }
                assertTrue("Save stays reachable with the keyboard open: " + visibleTexts(), onScreen(save) != null || onScreen(update) != null)
                if (keyboardShown()) device.pressBack()
                Thread.sleep(500)
                val listName = localized(locale, R.string.generated_title)
                device.swipe(width / 2, height / 3, width / 2, height * 3 / 4, 24)
                Thread.sleep(300)
                val linkDeadline = System.currentTimeMillis() + 10_000
                while (onScreen(listName) == null && System.currentTimeMillis() < linkDeadline) {
                    device.swipe(width / 2, height * 3 / 4, width / 2, height / 2, 24)
                    Thread.sleep(300)
                }
                tap { onScreen(listName) ?: error("no generated passwords link on screen, visible: " + visibleTexts()) }
                val heading = listName.uppercase()
                val headingDeadline = System.currentTimeMillis() + 10_000
                while (onScreen(heading) == null && System.currentTimeMillis() < headingDeadline) {
                    assertTrue("the recent list heading did not appear, visible: " + visibleTexts(), System.currentTimeMillis() < headingDeadline)
                    Thread.sleep(100)
                }
                capture("$language/$folder", "03-save-sheet-recent-list")
                device.pressBack()
                Thread.sleep(300)
                device.pressBack()
                Thread.sleep(400)
                shell("am force-stop $target")
                Thread.sleep(500)
            }
        }
    }
}
