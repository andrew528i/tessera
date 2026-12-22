package dev.panzer.tessera

import android.content.Intent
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
class Wave6A2Round2ShotsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val root = "/sdcard/Download/wave-6-a2-round2-shots"
    private var previousService = ""
    private var previousLocales = ""
    private var generatedBefore: Set<String> = emptySet()

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun localized(locale: String, id: Int, vararg args: Any): String {
        val config = Configuration(app.resources.configuration).apply { setLocale(Locale.forLanguageTag(locale)) }
        return app.createConfigurationContext(config).getString(id, *args)
    }

    private fun visibleTexts(): String =
        device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")

    private fun onScreen(node: UiObject2?): Boolean {
        val bounds = node?.visibleBounds ?: return false
        return bounds.width() > 0 && bounds.height() > 0 && bounds.centerX() >= 0 && bounds.centerY() >= 0 && bounds.centerX() < device.displayWidth && bounds.centerY() < device.displayHeight
    }

    private fun onScreen(text: String): UiObject2? =
        device.findObjects(By.text(text).pkg(app.packageName)).firstOrNull { onScreen(it) }

    private fun clearAnr() {
        val wait = device.findObject(By.text("Wait"))
        if (wait != null && onScreen(wait)) {
            wait.click()
            Thread.sleep(500)
        }
    }

    private fun scrollTo(text: String, up: Boolean, timeout: Long = 15_000): UiObject2 {
        val deadline = System.currentTimeMillis() + timeout
        val width = device.displayWidth
        val height = device.displayHeight
        while (true) {
            clearAnr()
            onScreen(text)?.let { return it }
            assertTrue("no \"$text\" on screen, visible: " + visibleTexts(), System.currentTimeMillis() < deadline)
            if (up) device.swipe(width / 2, height * 7 / 12, width / 2, height * 5 / 12, 20)
            else device.swipe(width / 2, height * 5 / 12, width / 2, height * 7 / 12, 20)
            Thread.sleep(300)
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

    private fun capture(folder: String, name: String) {
        Thread.sleep(400)
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "round two shots") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            previousService = shell("settings get secure autofill_service").trim()
            previousLocales = shell("cmd locale get-app-locales ${app.packageName}").trim().substringAfter("are [", "").substringBeforeLast("]")
            generatedBefore = app.generated.load().map { it.id }.toSet()
            app.vault.keepGenerated("qesZi4-vywjeq-gedgex", "github.com", null, "alex.morgan")
        }
        RecentLogins.forget(Target(null, target))
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        Thread.sleep(500)
    }

    @After
    fun restore() {
        shell("cmd locale set-app-locales ${app.packageName} --locales \"$previousLocales\"")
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
    fun captureTheSaveSheetWithoutACapturedPasswordInRussianAndGerman() {
        for ((locale, language) in listOf("ru" to "ru", "de" to "de")) {
            shell("cmd locale set-app-locales ${app.packageName} --locales $locale")
            Thread.sleep(1_500)
            for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                setTheme(mode)
                app.startActivity(
                    Intent()
                        .setClassName(app.packageName, "dev.panzer.tessera.autofill.AutofillActivity")
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        .putExtra("mode", "Save")
                        .putExtra("domain", "github.com")
                        .putExtra("username", "alex.morgan"),
                )
                val field = device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000)
                    ?: error("the save sheet did not open, visible: " + visibleTexts())
                Thread.sleep(500)
                scrollTo(localized(locale, R.string.reason_save_password), true)
                capture("$language/$folder", "01-no-password-reason")
                val listName = localized(locale, R.string.generated_title)
                tap { scrollTo(listName, false) }
                val use = localized(locale, R.string.recent_passwords_use)
                val rowDeadline = System.currentTimeMillis() + 15_000
                while (device.findObjects(By.text(use).pkg(app.packageName)).none { onScreen(it) }) {
                    assertTrue("no recent password row on screen, visible: " + visibleTexts(), System.currentTimeMillis() < rowDeadline)
                    Thread.sleep(150)
                }
                tap { device.findObjects(By.text(use).pkg(app.packageName)).first { onScreen(it) } }
                val chosen = localized(locale, R.string.recent_passwords_chosen, "Github")
                scrollTo(chosen, false)
                scrollTo(localized(locale, R.string.autofill_save_confirm), true)
                capture("$language/$folder", "02-chosen-recent-password")
                shell("am force-stop $target")
                Thread.sleep(600)
            }
        }
    }
}
