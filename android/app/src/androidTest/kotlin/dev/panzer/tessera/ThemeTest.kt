package dev.panzer.tessera

import android.content.res.Configuration
import android.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.core.content.ContextCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ThemeTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val device = UiDevice.getInstance(instrumentation)
    private val darkBackground = Color.rgb(0x0B, 0x0C, 0x0E)
    private val lightBackground = Color.rgb(0xF4, 0xF5, 0xF7)

    private fun night(): Boolean =
        (compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    private fun waitFor(what: String, timeout: Long = 15_000, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeout
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun background(): Int {
        val image = compose.onRoot().captureToImage().toPixelMap()
        val x = minOf(4, image.width - 1)
        val y = minOf(4, image.height - 1)
        return image[x, y].let { android.graphics.Color.argb((it.alpha * 255).toInt(), (it.red * 255).toInt(), (it.green * 255).toInt(), (it.blue * 255).toInt()) }
    }

    private fun close(actual: Int, expected: Int): Boolean =
        Math.abs(Color.red(actual) - Color.red(expected)) <= 4 &&
            Math.abs(Color.green(actual) - Color.green(expected)) <= 4 &&
            Math.abs(Color.blue(actual) - Color.blue(expected)) <= 4

    private fun setTheme(mode: ThemeMode) = runBlocking { app.settings.setTheme(mode) }

    @Test
    fun theChoicePersistsSurvivesARestartAndChangesTheRenderedBackground() {
        val setup = runBlocking { app.settings.values.first().setupSeen }
        runBlocking { app.settings.setSetupSeen(SETUP_VERSION) }
        val original = runBlocking { app.settings.values.first().theme }
        try {
            setTheme(ThemeMode.DARK)
            waitFor("dark night mode") { night() }
            waitFor("dark background") { close(background(), darkBackground) }
            assertEquals(ThemeMode.DARK, runBlocking { app.settings.values.first().theme })
            assertEquals("the launch window follows the chosen theme", darkBackground, ContextCompat.getColor(compose.activity, R.color.background))

            compose.activityRule.scenario.recreate()
            compose.waitForIdle()
            assertTrue("the recreated activity starts dark without a flash", night())
            waitFor("dark background after restart") { close(background(), darkBackground) }
            assertEquals(ThemeMode.DARK, runBlocking { app.settings.values.first().theme })

            setTheme(ThemeMode.LIGHT)
            waitFor("light night mode") { !night() }
            waitFor("light background") { close(background(), lightBackground) }
            assertEquals("the launch window turns light", lightBackground, ContextCompat.getColor(compose.activity, R.color.background))

            compose.activityRule.scenario.recreate()
            compose.waitForIdle()
            assertTrue("the recreated activity starts light without a flash", !night())
            waitFor("light background after restart") { close(background(), lightBackground) }
        } finally {
            setTheme(original)
            waitFor("the test restores the theme") { close(background(), if (night()) darkBackground else lightBackground) }
            runBlocking { app.settings.setSetupSeen(setup) }
        }
    }

    @Test
    fun systemFollowsTheSystemColorScheme() {
        val setup = runBlocking { app.settings.values.first().setupSeen }
        runBlocking { app.settings.setSetupSeen(SETUP_VERSION) }
        val original = runBlocking { app.settings.values.first().theme }
        try {
            setTheme(ThemeMode.SYSTEM)
            device.executeShellCommand("cmd uimode night no")
            waitFor("system light") { !night() && close(background(), lightBackground) }
            device.executeShellCommand("cmd uimode night yes")
            waitFor("system dark") { night() && close(background(), darkBackground) }
            device.executeShellCommand("cmd uimode night no")
            waitFor("system light again") { !night() && close(background(), lightBackground) }
            assertEquals(ThemeMode.SYSTEM, runBlocking { app.settings.values.first().theme })
        } finally {
            device.executeShellCommand("cmd uimode night auto")
            setTheme(original)
            waitFor("the test restores the theme") { close(background(), if (night()) darkBackground else lightBackground) }
            runBlocking { app.settings.setSetupSeen(setup) }
        }
    }
}
