package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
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
class Wave6H4ShotsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val language = app.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/wave-6-h4-shots/android/$language"
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            device.executeShellCommand("mkdir -p $shots/light $shots/dark")
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }

        override fun after() {
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    @After
    fun leaveClean() {
        runBlocking { runCatching { app.settings.setTheme(ThemeMode.SYSTEM) } }
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear", timeout)
        }
    }

    private fun capture(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(400)
        device.executeShellCommand("screencap -p $shots/$folder/$name.png")
        assertTrue("cannot write $name", device.executeShellCommand("ls $shots/$folder/$name.png").contains(name))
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

    private fun open(title: String) {
        waitFor("entries")
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:$title"))
        waitFor("entry:$title")
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("title")
    }

    @Test
    fun captureMarkdownNoteAndOptionsInBothThemes() {
        val rich = "# Trip to Rome\n\n- [x] Book flights\n- [x] Reserve hotel\n  - [ ] Check in early\n- [ ] Rent a car\n\n## Day one\n\n1. Colosseum\n2. Roman Forum\n\nBring **passport** and *insurance* papers, code `ROMA2026`, ~~old plan~~.\n\n> The tickets are in the blue folder.\n\n---\n\nSee [the venue](https://example.com/venue).\n\n| Day | Plan |\n| --- | --- |\n| Mon | Colosseum |\n| Tue | Vatican |\n\n```text\nReservation: 8H7K2\n```"
        val protectedBody = "# Cabin codes\n\n- [x] Gate **4412**\n- [ ] Alarm `9-1-4`\n\n> The key is with *the neighbour*."
        runBlocking {
            app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Trip to Rome", false), FieldValue("notes", rich, false)), null)
            app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Shopping list", false), FieldValue("notes", "Milk\nBread\nEggs\nCoffee", false)), null)
            val locked = app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Protected note", false), FieldValue("notes", protectedBody, true)), null)
            app.vault.update(locked, listOf(FieldValue("notes", protectedBody, true)), null)
        }
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            open("Trip to Rome")
            waitFor("noteMarkdown")
            capture(folder, "item-markdown")
            compose.onNodeWithTag("mdCopyRaw").performScrollTo()
            capture(folder, "item-markdown-bottom")
            device.pressBack()
            open("Shopping list")
            waitFor("field:notes")
            capture(folder, "item-plain")
            device.pressBack()
            open("Trip to Rome")
            compose.onNodeWithTag("edit").performClick()
            waitFor("edit:notes")
            compose.onNodeWithTag("optionMarkdown").performScrollTo()
            capture(folder, "editor-options")
            compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
            waitFor("mdPreview")
            compose.onNodeWithTag("mdPreview").performScrollTo()
            capture(folder, "editor-preview")
            compose.onNodeWithTag("cancel").performScrollTo().performClick()
            waitFor("title")
            device.pressBack()
            open("Protected note")
            waitFor("noteMarkdown")
            waitFor("noteMarkdownMasked")
            capture(folder, "item-protected")
            compose.onNodeWithTag("edit").performClick()
            waitFor("edit:notes")
            compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
            waitFor("mdPreview")
            waitFor("mdPreviewMasked")
            compose.onNodeWithTag("mdPreview").performScrollTo()
            capture(folder, "editor-protected-preview")
            compose.onNodeWithTag("cancel").performScrollTo().performClick()
            waitFor("title")
            device.pressBack()
        }
    }
}
