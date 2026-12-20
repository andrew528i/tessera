package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class Wave5KShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val context = instrumentation.context
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/wave-5-k-shots/$language"
    private val prompts = setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
    private var setup = 0
    private var declined: Set<String> = emptySet()
    private var theme = ThemeMode.SYSTEM

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                val current = app.settings.values.first()
                setup = current.setupSeen
                declined = current.declined
                theme = current.theme
                app.settings.setSetupSeen(SETUP_VERSION)
                app.settings.decline(prompts)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Shots phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password)
                    app.vault.enter()
                }
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(LeavesNoEntries()).around(ServiceOff()).around(unlocked).around(compose)

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear", timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun click(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performClick()
    }

    private fun clickScrolled(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun scrollTo(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo()
        compose.waitForIdle()
    }

    private fun night(mode: ThemeMode): Boolean =
        (compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            (if (mode == ThemeMode.DARK) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val deadline = System.currentTimeMillis() + 15_000
        while (!night(mode)) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        compose.waitForIdle()
        Thread.sleep(400)
    }

    private fun capture(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(400)
        shell("mkdir -p $root/$folder")
        shell("screencap -p $root/$folder/$name.png")
        assertTrue("cannot write $name", shell("ls $root/$folder/$name.png").contains(name))
    }

    @Test
    fun captureTheThemeLogoAndTitleShots() {
        val entries = listOf(
            Triple("GitHub", "https://github.com", "alex.morgan"),
            Triple("Госуслуги", "https://gosuslugi.ru", "alex.morgan"),
            Triple("RuTracker", "https://rutracker.org", "alex_morgan"),
            Triple("Seven Sky", "https://lk.seven-sky.net", "alex.morgan"),
            Triple("Apple", "https://apple.com", "alex.morgan@icloud.com"),
            Triple("X", "https://x.com", "alex_morgan"),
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
        val sites = entries.map { it.second }.filter { it.isNotEmpty() }
        val deadline = System.currentTimeMillis() + 45_000
        for (site in sites) {
            while (runBlocking { WebsiteIcons.load(app, site, fetch = true) } == null) {
                if (System.currentTimeMillis() >= deadline) break
                Thread.sleep(300)
            }
        }
        waitFor("entry:GitHub")
        Thread.sleep(700)

        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:GitHub")
            capture(folder, "10-vault-mixed-icons")

            click("settings")
            waitFor("theme")
            scrollTo("theme")
            capture(folder, "11-settings-appearance")
            click("theme")
            waitFor("theme:light")
            capture(folder, "12-theme-dialog")
            val close = device.wait(Until.findObject(By.text(app.getString(R.string.settings_close)).pkg(app.packageName)), 5_000)
            if (close != null) close.click() else device.pressBack()
            waitGone("theme:light")
            device.pressBack()
            waitFor("entries")

            runBlocking { app.vault.lock() }
            waitFor("password")
            capture(folder, "13-unlock")
            compose.onNodeWithTag("password").performTextInput(password)
            click("unlock")
            waitFor("entries")

        }
    }

    @org.junit.After
    fun leaveClean() {
        runBlocking {
            runCatching { app.settings.setTheme(theme) }
            runCatching { app.settings.setSetupSeen(setup) }
            runCatching {
                app.settings.forgetDeclined(prompts)
                app.settings.decline(declined)
            }
        }
    }
}
