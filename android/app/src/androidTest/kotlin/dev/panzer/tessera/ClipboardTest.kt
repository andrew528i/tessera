package dev.panzer.tessera

import android.content.ClipDescription
import android.content.ClipboardManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import androidx.work.WorkManager
import dev.panzer.tessera.data.Clipboard
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ClipboardTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication

    private fun clipboard(): String? {
        var text: String? = null
        instrumentation.uiAutomation.adoptShellPermissionIdentity("android.permission.READ_CLIPBOARD_IN_BACKGROUND")
        try {
            instrumentation.runOnMainSync {
                text = app.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
            }
        } finally {
            instrumentation.uiAutomation.dropShellPermissionIdentity()
        }
        return text
    }

    @Test
    fun aCopiedSecretIsClearedWhileTesseraIsInTheBackground() {
        val secret = "clip-${System.nanoTime()}"
        instrumentation.runOnMainSync { Clipboard.copy(app, secret, sensitive = true) }
        assertEquals(secret, clipboard())
        UiDevice.getInstance(instrumentation).pressHome()
        Thread.sleep(Clipboard.CLEAR_AFTER_MILLIS)
        val deadline = System.currentTimeMillis() + 60_000
        while (clipboard() == secret) {
            assertTrue("the secret is still on the clipboard a minute after it should have been cleared", System.currentTimeMillis() < deadline)
            Thread.sleep(1_000)
        }
    }

    @Test
    fun everyCopyIsMarkedSensitiveEvenAPlainUsernameInTheOrdinarySpace() {
        assertFalse(app.vault.isHidden())
        val username = "user-${System.nanoTime()}"
        WorkManager.getInstance(app).cancelUniqueWork(Clipboard.CLEARING).result.get()
        instrumentation.runOnMainSync { Clipboard.copy(app, username, sensitive = false) }
        assertEquals(username, clipboard())
        var marked = false
        instrumentation.uiAutomation.adoptShellPermissionIdentity("android.permission.READ_CLIPBOARD_IN_BACKGROUND")
        try {
            instrumentation.runOnMainSync {
                marked = app.getSystemService(ClipboardManager::class.java).primaryClipDescription?.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) == true
            }
        } finally {
            instrumentation.uiAutomation.dropShellPermissionIdentity()
        }
        assertTrue("keyboards keep no history of any copy from Tessera, so hidden and ordinary copies look the same", marked)
        assertFalse("a plain copy stays on the clipboard in every space", WorkManager.getInstance(app).getWorkInfosForUniqueWork(Clipboard.CLEARING).get().any { !it.state.isFinished })
    }
}
