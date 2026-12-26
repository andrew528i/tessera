package dev.panzer.tessera

import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.ShortcutManager
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.generator
import dev.panzer.tessera.quick.GenerateActivity
import dev.panzer.tessera.quick.QuickActivity
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.Style

@RunWith(AndroidJUnit4::class)
class ShortcutsTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication

    private fun clipboard(): String? {
        var text: String? = null
        instrumentation.runOnMainSync { text = app.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString() }
        return text
    }

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun start(intent: Intent) = app.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))

    @Test
    fun theLauncherShortcutsOpenSearchANewLoginAndGenerateAPasswordWithoutUnlocking() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        app.expectingReturn = false
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
        }

        val shortcuts = app.getSystemService(ShortcutManager::class.java).manifestShortcuts.associateBy { it.id }
        assertEquals(setOf("search", "new_login", "generate"), shortcuts.keys)
        assertTrue("every shortcut opens this app", shortcuts.values.all { it.intent?.component?.packageName == app.packageName })
        assertEquals(QuickActivity::class.java.name, shortcuts.getValue("search").intent?.component?.className)
        assertEquals(MainActivity.NEW_LOGIN, shortcuts.getValue("new_login").intent?.action)
        assertEquals(GenerateActivity::class.java.name, shortcuts.getValue("generate").intent?.component?.className)

        val saved = runBlocking { app.settings.values.first() }
        try {
            runBlocking { app.settings.setSetupSeen(SETUP_VERSION) }
            runBlocking { app.settings.setGenerator(Style.PIN, 9) }
            app.vault.lock()
            instrumentation.runOnMainSync { app.getSystemService(ClipboardManager::class.java).clearPrimaryClip() }
            val before = app.generated.load().map { it.id }.toSet()
            start(Intent(app, GenerateActivity::class.java))
            var made = ""
            waitFor("a nine digit PIN waits in the history on this phone without unlocking") {
                made = app.generated.load().firstOrNull { it.id !in before && '-' in it.id }?.password.orEmpty()
                made.matches(Regex("""\d{9}"""))
            }
            assertEquals(Stage.Locked, app.vault.stage.value)
            start(Intent(app, QuickActivity::class.java))
            waitFor("the PIN is on the clipboard") { clipboard() == made }
            device.pressBack()

            runBlocking {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            waitFor("the password moved into the vault history after unlocking") { app.generated.load().any { it.password == made && '-' !in it.id } }
            runBlocking { app.vault.forgetGenerated(app.generated.load().first { it.password == made }.id) }

            start(Intent(app, QuickActivity::class.java).setAction(Intent.ACTION_VIEW))
            device.wait(Until.findObject(By.text("Search").pkg(app.packageName)), 15_000) ?: error("the search sheet did not open, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
            device.pressBack()

            ActivityScenario.launch<MainActivity>(Intent(app, MainActivity::class.java).setAction(MainActivity.NEW_LOGIN)).use {
                device.wait(Until.findObject(By.text("New login")), 15_000) ?: error("the editor for a new login did not open, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
            }
        } finally {
            runBlocking {
                val (style, length) = saved.generator()
                app.settings.setGenerator(style, length)
                app.settings.setSetupSeen(saved.setupSeen)
            }
            app.vault.lock()
        }
    }
}