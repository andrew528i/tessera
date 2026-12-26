package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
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
import dev.panzer.tessera.ui.components.ALL_GROUPS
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
class Wave6A2ShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val prompts = setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
    private val language = app.resources.configuration.locales[0].language
    private val root = "/sdcard/Download/wave-6-a2-shots/$language"
    private var generatedId = ""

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
                app.vault.groups.value.filter { it.name.startsWith("A2 ") || it.name == "Family" }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
                app.generated.load().forEach { runCatching { app.vault.forgetGenerated(it.id) } }
                app.vault.createGroup("Family")
                generatedId = app.vault.keepGenerated("qesZi4-vywjeq-gedgex", "github.com", null, "alex.morgan")
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "A2 GitHub", false),
                        FieldValue("username", "alex.morgan", false),
                        FieldValue("password", "correct-horse-42", true),
                        FieldValue("urls", "https://github.com", false),
                        FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                    ),
                    null,
                )
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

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

    private fun hideKeyboard() {
        val shown = { shell("dumpsys input_method").contains("mInputShown=true") }
        if (shown()) {
            device.pressBack()
            compose.waitUntil(10_000) { !shown() }
        }
    }

    private fun clickScrolled(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    @Test
    fun captureTheRecentPasswordEntryPoints() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:A2 GitHub")
            compose.onNodeWithTag("entry:A2 GitHub").performClick()
            waitFor("edit")
            compose.onNodeWithTag("edit").performClick()
            waitFor("edit:title")
            capture(folder, "01-editor-password")
            compose.onNodeWithTag("generate").performClick()
            waitFor("generated")
            waitFor("recent:$generatedId")
            capture(folder, "02-generator-recent")
            device.pressBack()
            waitGone("generated")
            compose.onNodeWithTag("cancel").performClick()
            waitFor("title")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
            compose.onNodeWithTag("settings").performClick()
            waitFor("syncNow")
            clickScrolled("groups")
            waitFor("groupRow:Family")
            compose.onNodeWithTag("newGroup").performClick()
            waitFor("groupName")
            compose.onNodeWithTag("groupName").performTextInput("x")
            compose.onNodeWithTag("groupName").performTextClearance()
            waitFor("groupNameReason")
            capture(folder, "04-new-group-reason")
            hideKeyboard()
            device.pressBack()
            waitGone("groupName")
            device.pressBack()
            waitFor("syncNow")
            device.pressBack()
            waitFor("entries")
        }
    }
}
