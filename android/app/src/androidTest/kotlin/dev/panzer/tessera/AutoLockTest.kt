package dev.panzer.tessera

import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AutoLockTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun anOpenAppLocksAfterTheChosenIdleTimeAndATouchStartsItAgain() {
        val link = InstrumentationRegistry.getArguments().getString("link")
        val password = InstrumentationRegistry.getArguments().getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        val chosen = runBlocking { app.settings.values.first().autoLockMinutes }
        try {
            runBlocking {
                app.settings.setAutoLock(1)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
            }
            compose.waitUntil(15_000) { app.vault.stage.value == Stage.Unlocked && (compose.exists("syncStatus") || compose.exists("setup")) }
            Thread.sleep(40_000)
            val screen = compose.onNodeWithTag(if (compose.exists("syncStatus")) "syncStatus" else "setup", useUnmergedTree = true).fetchSemanticsNode().boundsInWindow
            device.click(screen.left.toInt() + 8, screen.top.toInt() + 8)
            Thread.sleep(40_000)
            assertEquals("a touch starts the idle time again", Stage.Unlocked, app.vault.stage.value)
            val deadline = System.currentTimeMillis() + 40_000
            while (app.vault.stage.value != Stage.Locked && System.currentTimeMillis() < deadline) Thread.sleep(500)
            assertEquals("the open app locks once nobody touches it", Stage.Locked, app.vault.stage.value)
        } finally {
            runBlocking { app.settings.setAutoLock(chosen) }
        }
    }
}
