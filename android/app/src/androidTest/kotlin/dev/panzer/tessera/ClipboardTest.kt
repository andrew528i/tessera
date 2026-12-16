package dev.panzer.tessera

import android.content.ClipboardManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Clipboard
import org.junit.Assert.assertEquals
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
}
