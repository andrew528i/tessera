package dev.panzer.tessera

import android.content.res.Configuration
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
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
class SheetShotsTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val tile = "${app.packageName}/dev.panzer.tessera.quick.QuickTile"
    private val field = By.clazz("android.widget.EditText").pkg(app.packageName)
    private val size = if (app.resources.configuration.fontScale > 1f) "large" else "default"
    private val shots = "/sdcard/Download/wave-8-w10-sheets/$size"

    private fun shell(command: String) = device.executeShellCommand(command).trim()

    private fun capture(folder: String, name: String) {
        Thread.sleep(600)
        shell("mkdir -p $shots/$folder")
        shell("screencap -p $shots/$folder/$name.png")
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((app.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun bindTile() {
        shell("cmd statusbar remove-tile $tile")
        shell("cmd statusbar add-tile $tile")
        val bound = System.currentTimeMillis() + 15_000
        while ("ServiceRecord" !in shell("dumpsys activity services $tile")) {
            assertTrue("System UI never bound the tile", System.currentTimeMillis() < bound)
            Thread.sleep(200)
        }
    }

    private fun openQuick() {
        repeat(3) {
            bindTile()
            shell("cmd statusbar click-tile $tile")
            if (device.wait(Until.hasObject(field), 5_000)) return
        }
        throw AssertionError("the tile never opened the quick sheet")
    }

    private fun closeQuick() {
        while (device.hasObject(field) || device.hasObject(By.desc(app.getString(R.string.quick_open)))) {
            device.pressBack()
            Thread.sleep(400)
        }
    }

    private suspend fun create(kind: Kind, vararg fields: Pair<String, String>) =
        app.vault.create(kind, fields.map { (name, value) -> FieldValue(name, value, name == "password" || name == "card.number") }, null)

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            create(Kind.LOGIN, "title" to "Figma", "username" to "anna.schmidt@example.com", "password" to "violet-harbor-27", "urls" to "https://www.figma.com")
            create(Kind.LOGIN, "title" to "Only a title")
            create(Kind.LOGIN, "title" to "Bank PIN login", "password" to "violet-harbor-27")
            create(Kind.LOGIN, "title" to "Stadtwerke München Kundenportal für Strom, Gas und Fernwärme", "username" to "anna.schmidt@example.com", "password" to "quiet-lantern-81")
            create(Kind.CARD, "title" to "Debit card", "card.number" to "4000056655665556")
        }
    }

    @After
    fun restore() {
        closeQuick()
        shell("cmd statusbar remove-tile $tile")
        runBlocking { runCatching { app.settings.setTheme(ThemeMode.SYSTEM) } }
    }

    @Test
    fun captureQuickSheet() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            openQuick()
            capture(folder, "01-quick-list")
            device.findObject(field)?.text = "a"
            device.wait(Until.findObject(By.text("Only a title")), 10_000)?.click()
            device.wait(Until.gone(field), 5_000)
            capture(folder, "02-quick-title-only")
            device.pressBack()
            device.wait(Until.findObject(By.text("Bank PIN login")), 10_000)?.click()
            device.wait(Until.gone(field), 5_000)
            capture(folder, "03-quick-password-only")
            device.pressBack()
            device.wait(Until.findObject(By.text("Figma")), 10_000)?.click()
            device.wait(Until.findObject(By.desc(app.getString(R.string.quick_copy, app.getString(R.string.field_password)))), 10_000)?.click()
            capture(folder, "04-quick-copied")
            device.pressBack()
            device.wait(Until.hasObject(field), 5_000)
            capture(folder, "05-quick-back-keeps-search")
            closeQuick()
        }
    }
}
