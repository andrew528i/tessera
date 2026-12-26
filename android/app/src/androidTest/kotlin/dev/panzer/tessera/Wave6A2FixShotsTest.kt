package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.theme.ThemeMode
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
class Wave6A2FixShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val prompts = setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
    private val root = "/sdcard/Download/wave-6-a2-fix-shots"
    private var thirdId = ""

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                app.settings.setSetupSeen(SETUP_VERSION)
                app.settings.decline(prompts)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Shots phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password)
                    app.vault.enter()
                }
                app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
                app.generated.load().forEach { runCatching { app.vault.forgetGenerated(it.id) } }
                val made = listOf(
                    "qesZi4-vywjeq-gedgex" to "github.com",
                    "TuvEq8-pyrfac-huxdec" to "gitlab.com",
                    "Mabc12-defghi-jklmno" to "example.org",
                ).map { (pass, domain) -> app.vault.keepGenerated(pass, domain, null, "alex.morgan") }
                thirdId = made.last()
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "A2 GitHub", false),
                        FieldValue("username", "alex.morgan", false),
                        FieldValue("password", "correct-horse-42", true),
                        FieldValue("urls", "https://github.com", false),
                    ),
                    null,
                )
            }
        }

        override fun after() {
            runBlocking {
                app.vault.entries.value.filter { it.title.startsWith("A2 ") }.forEach { runCatching { app.vault.purge(it.id) } }
                app.generated.load().forEach { runCatching { app.vault.forgetGenerated(it.id) } }
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(compose)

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
    fun captureTheGeneratorSheetAndTheUnlockReasonInRussianAndGerman() {
        try {
            for ((locale, language) in listOf("ru" to "ru", "de" to "de")) {
                shell("cmd locale set-app-locales ${app.packageName} --locales $locale")
                Thread.sleep(2_000)
                compose.waitUntil(15_000) { compose.exists("entries") }
                assertTrue("the app speaks $language, not ${app.resources.configuration.locales[0]}", app.resources.configuration.locales[0].language == language)
                for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                    setTheme(mode)
                    waitFor("entry:A2 GitHub")
                    compose.onNodeWithTag("entry:A2 GitHub").performClick()
                    waitFor("edit")
                    compose.onNodeWithTag("edit").performClick()
                    waitFor("edit:title")
                    compose.onNodeWithTag("generate").performClick()
                    waitFor("generated")
                    waitFor("recent:$thirdId")
                    compose.onNodeWithTag("recent:$thirdId").performScrollTo()
                    capture("$language/$folder", "01-generator-sheet")
                    device.pressBack()
                    waitGone("generated")
                    compose.onNodeWithTag("cancel").performClick()
                    waitFor("title")
                    compose.onNodeWithTag("back").performClick()
                    waitFor("entries")

                    compose.onNodeWithTag("lock").performClick()
                    waitFor("password")
                    compose.onNodeWithTag("password").performTextInput("x")
                    compose.onNodeWithTag("password").performTextClearance()
                    waitFor("unlockReason")
                    capture("$language/$folder", "02-unlock-reason")
                    compose.onNodeWithTag("password").performTextInput(password)
                    compose.onNodeWithTag("password").performImeAction()
                    waitFor("entries")
                }
            }
        } finally {
            shell("cmd locale set-app-locales ${app.packageName} --locales \"\"")
            runBlocking { runCatching { app.settings.setTheme(ThemeMode.SYSTEM) } }
        }
    }
}
