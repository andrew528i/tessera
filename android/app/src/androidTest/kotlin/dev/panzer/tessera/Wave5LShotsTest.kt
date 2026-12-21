package dev.panzer.tessera

import android.content.res.Configuration
import android.util.Base64
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.theme.ThemeMode
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class Wave5LShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/wave-5-l-shots/$language"
    private val password = "correct horse battery"

    @get:Rule
    val rule = compose

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun capture(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(450)
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        compose.waitForIdle()
    }

    private fun seedIcons() {
        WebsiteIcons.clear(app)
        val directory = File(app.cacheDir, "website-icons").apply { mkdirs() }
        val json = JSONObject(instrumentation.context.assets.open("website-icons.json").bufferedReader().use { it.readText() })
        for (host in json.keys()) {
            val entry = json.getJSONObject(host)
            val png = Base64.decode(entry.getString("png"), Base64.DEFAULT)
            File(directory, "$host.png").writeBytes(png)
            File(directory, "$host.quality").writeText(entry.getString("quality"))
        }
    }

    private fun waitFor(tag: String, millis: Long = 20_000) {
        compose.waitUntil(millis) {
            compose.onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun leaveClean() {
        runBlocking {
            runCatching { app.reset(password) }
            runCatching { app.settings.setTheme(ThemeMode.SYSTEM) }
            runCatching { app.settings.setSetupSeen(0) }
        }
    }

    @Test
    fun captureTheIconListInBothThemes() {
        val setup = runBlocking { app.settings.values.let { it.first().setupSeen } }
        val theme = runBlocking { app.settings.values.first().theme }
        val websiteIcons = runBlocking { app.settings.values.first().websiteIcons }
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unpaired) runCatching { app.reset(password) }.onFailure { app.resetUnlocked() }
                app.settings.setSetupSeen(SETUP_VERSION)
                app.settings.setWebsiteIcons(true)
                app.vault.createVault(password, "Icon shots phone")
                app.vault.enter()
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
            seedIcons()
            val hosts = listOf("github.com", "gosuslugi.ru", "rutracker.org", "lk.seven-sky.net", "apple.com", "x.com", "en.wikipedia.org", "web.dev")
            runBlocking {
                for (host in hosts) WebsiteIcons.load(app, "https://$host", fetch = false)
            }
            val entries = listOf(
                Triple("GitHub", "https://github.com", "alex.morgan"),
                Triple("Госуслуги", "https://gosuslugi.ru", "alex.morgan"),
                Triple("RuTracker", "https://rutracker.org", "alex_morgan"),
                Triple("Seven Sky", "https://lk.seven-sky.net", "alex.morgan"),
                Triple("Apple", "https://apple.com", "alex.morgan@icloud.com"),
                Triple("X", "https://x.com", "alex_morgan"),
                Triple("Wikipedia", "https://en.wikipedia.org", "alex_morgan"),
                Triple("web.dev", "https://web.dev", "alex_morgan"),
                Triple("Library", "", "alex_morgan"),
            )
            runBlocking {
                for ((title, url, username) in entries) {
                    app.vault.create(
                        Kind.LOGIN,
                        listOf(
                            FieldValue("title", title, false),
                            FieldValue("username", username, false),
                            FieldValue("password", "correct-horse-42", true),
                        ) + if (url.isNotEmpty()) listOf(FieldValue("urls", url, false)) else emptyList(),
                        null,
                    )
                }
            }
            runBlocking { app.vault.reload() }
            waitFor("entry:GitHub")
            Thread.sleep(500)
            for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                setTheme(mode)
                waitFor("entry:GitHub")
                capture(folder, "00-list")
                compose.onNodeWithTag("entry:RuTracker").performClick()
                waitFor("title")
                capture(folder, "01-details-rutracker")
                compose.onNodeWithTag("back").performClick()
                waitFor("entry:GitHub")
            }
        } finally {
            runBlocking {
                runCatching { app.settings.setTheme(theme) }
                runCatching { app.settings.setWebsiteIcons(websiteIcons) }
                runCatching { app.settings.setSetupSeen(setup) }
            }
            leaveClean()
        }
    }
}
