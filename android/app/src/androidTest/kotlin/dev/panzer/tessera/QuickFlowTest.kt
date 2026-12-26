package dev.panzer.tessera

import android.content.ClipboardManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class QuickFlowTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val tile = "${app.packageName}/dev.panzer.tessera.quick.QuickTile"

    private fun shell(command: String) = device.executeShellCommand(command).trim()

    private fun find(selector: androidx.test.uiautomator.BySelector, what: String): UiObject2 =
        device.wait(Until.findObject(selector), 15_000)
            ?: error("no $what on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun steady(selector: androidx.test.uiautomator.BySelector, what: String): UiObject2 {
        var last = find(selector, what).visibleBounds
        repeat(20) {
            Thread.sleep(150)
            val now = find(selector, what).visibleBounds
            if (now == last) return find(selector, what)
            last = now
        }
        return find(selector, what)
    }

    private fun clipboard(): String {
        var text = ""
        val deadline = System.currentTimeMillis() + 5_000
        while (System.currentTimeMillis() < deadline) {
            instrumentation.runOnMainSync {
                text = app.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString().orEmpty()
            }
            if (text.isNotEmpty()) return text
            Thread.sleep(100)
        }
        return text
    }

    private fun openSheet() {
        val field = By.clazz("android.widget.EditText").pkg(app.packageName)
        val deadline = System.currentTimeMillis() + 15_000
        while (System.currentTimeMillis() < deadline) {
            shell("cmd statusbar click-tile $tile")
            if (device.wait(Until.hasObject(field), 3_000)) return
        }
        error("the tile never opened the search sheet, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun clearClipboard() = instrumentation.runOnMainSync { app.getSystemService(ClipboardManager::class.java).clearPrimaryClip() }

    @Test
    fun theTileOpensASearchSheetThatCopiesPasswordsAndCodes() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        val title = "Quick ${System.nanoTime() % 100_000}"
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", title, false),
                    FieldValue("username", "quick@example.com", false),
                    FieldValue("password", "quick-pass-1", true),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                ),
                null,
            )
        }
        shell("cmd statusbar add-tile $tile")
        val bound = System.currentTimeMillis() + 15_000
        while ("ServiceRecord" !in shell("dumpsys activity services $tile")) {
            assertTrue("System UI never bound the tile", System.currentTimeMillis() < bound)
            Thread.sleep(200)
        }
        try {
            openSheet()
            find(By.clazz("android.widget.EditText").pkg(app.packageName), "the search field").text = title
            steady(By.text(title).clazz("android.widget.TextView"), "the entry").click()
            find(By.desc("Copy Username"), "the username copy button")
            clearClipboard()
            find(By.desc("Copy Password"), "the password copy button").click()
            assertEquals("quick-pass-1", clipboard())
            find(By.text("Password copied"), "the copy confirmation")
            clearClipboard()
            find(By.desc("Copy One-time code"), "the code copy button").click()
            assertTrue("a six digit code", Regex("""\d{6}""").matches(clipboard()))
            device.pressBack()
            device.wait(Until.gone(By.text("quick@example.com")), 10_000)
            val search = By.clazz("android.widget.EditText").pkg(app.packageName)
            assertEquals("Back keeps the search text", title, find(search, "the search field").text)
            repeat(3) { if (!device.wait(Until.gone(search), 1_500)) device.pressBack() }
            assertTrue("Back closed the sheet", device.wait(Until.gone(search), 10_000))

            app.vault.lock()
            openSheet()
            find(By.text("Master password"), "the unlock sheet")
            find(By.clazz("android.widget.EditText").pkg(app.packageName), "the password field").click()
            shell("input text ${password!!.replace(" ", "%s")}")
            find(By.text("Unlock"), "the unlock button").click()
            find(By.text("Search"), "the search field after unlocking")
            assertEquals(Stage.Unlocked, app.vault.stage.value)
            device.pressBack()
        } finally {
            shell("cmd statusbar remove-tile $tile")
        }
    }
}