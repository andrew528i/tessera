package dev.panzer.tessera

import android.content.res.Configuration
import android.view.KeyEvent
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextInputSelection
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.printToString
import androidx.compose.ui.text.TextRange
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
import org.junit.Assert.assertEquals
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
class NoteEditingTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val shots = "/sdcard/Download/wave-9-note-websites"
    private val compose = createAndroidComposeRule<MainActivity>()

    private val unlocked = object : ExternalResource() {
        private var setupSeen = 0

        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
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
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun typed(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.EditableText].text

    private fun shot(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(600)
        device.executeShellCommand("mkdir -p $shots/$folder")
        device.executeShellCommand("screencap -p $shots/$folder/$name.png")
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    private fun editor(): Pair<Int, Int> {
        val deadline = System.currentTimeMillis() + 10_000
        while (true) {
            val dump = device.executeShellCommand("dumpsys input_method")
            val input = Regex("""inputType=0x([0-9a-f]+)""").findAll(dump).lastOrNull()?.groupValues?.get(1)
            val options = Regex("""imeOptions=0x([0-9a-f]+)""").findAll(dump).lastOrNull()?.groupValues?.get(1)
            if (input != null && options != null && input != "0") return input.toInt(16) to options.toLong(16).toInt()
            assertTrue("no editor reached the keyboard:\n$dump", System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    private fun pressEnterOnTheKeyboard(tag: String) {
        compose.onNodeWithTag(tag).performScrollTo().performClick()
        compose.waitUntil(10_000) { device.executeShellCommand("dumpsys input_method").contains("mInputShown=true") }
        val (input, options) = editor()
        assertTrue("the editor asks for several lines: 0x${input.toString(16)}", input and MULTI_LINE != 0)
        assertTrue("Enter starts a new line instead of an action: 0x${options.toString(16)}", options and NO_ENTER_ACTION != 0 && options and 0xff == 0)
        device.pressEnter()
        device.executeShellCommand("input text second")
    }

    @Test
    fun enterStartsANewLineInEveryNoteAndAProtectedNoteStaysUnlearned() {
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Secure note")
        compose.onNodeWithTag("kind:Secure note").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("edit:notes").performTextInput("first")
        pressEnterOnTheKeyboard("edit:notes")
        compose.waitUntil(10_000) { typed("edit:notes").contains("\n") }
        assertEquals("first\nsecond", typed("edit:notes"))
        shot("keyboard", "note-new-line")
        compose.onNodeWithTag("cancel").performClick()
        waitFor("discard")
        compose.onNodeWithTag("discard").performClick()

        runBlocking { app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Safe codes", false), FieldValue("notes", "first", true)), null) }
        waitFor("entry:Safe codes")
        compose.onNodeWithTag("entry:Safe codes").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        pressEnterOnTheKeyboard("edit:notes")
        val (input, _) = editor()
        assertTrue("the keyboard treats a protected note as a password: 0x${input.toString(16)}", input and VARIATION_MASK == VARIATION_PASSWORD)
        assertTrue("no suggestions for protected text: 0x${input.toString(16)}", input and AUTO_CORRECT == 0)
        compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("edit:notes"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        shot("keyboard", "protected-note-new-line")
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(10_000) { runBlocking { app.vault.item(app.vault.entries.value.first { it.title == "Safe codes" }.id) }.fields.any { it.name == "notes" && it.value.contains("\n") } }
    }

    @Test
    fun aNoteCanHaveWebsitesThatAreNeverAskedForUntilWanted() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            val title = "Team wiki $folder"
            waitFor("add")
            compose.onNodeWithTag("add").performClick()
            waitFor("kind:Secure note")
            compose.onNodeWithTag("kind:Secure note").performClick()
            waitFor("edit:title")
            compose.onNodeWithTag("edit:title").performTextInput(title)
            compose.onNodeWithTag("edit:notes").performTextInput("# Wiki\n- [ ] Read the handbook")
            assertTrue("no website field until it is wanted", !compose.exists("edit:urls:0"))
            device.pressBack()
            shot(folder, "01-editor-quiet-add-website")
            compose.onNodeWithTag("addNoteWebsite").performScrollTo().performClick()
            waitFor("edit:urls:0")
            compose.onNodeWithTag("edit:urls:0").performTextInput("github.com")
            compose.onNodeWithTag("addWebsite").performScrollTo().performClick()
            waitFor("edit:urls:1")
            compose.onNodeWithTag("edit:urls:1").performTextInput("docs.github.com")
            device.pressBack()
            shot(folder, "02-editor-websites")
            compose.onNodeWithTag("save").performClick()
            waitFor("title")
            val saved = app.vault.entries.value.first { it.title == title }
            assertEquals(Kind.NOTE, saved.kind)
            assertEquals(listOf("https://github.com", "https://docs.github.com"), saved.urls)
            shot(folder, "03-details")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
            shot(folder, "04-list")
        }
    }

    @Test
    fun aWebsiteAddedToANoteBringsTheSiteIconAndRemovingItBringsBackTheLetter() {
        runBlocking { app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Code reviews", false), FieldValue("notes", "Checklist for pull requests", false)), null) }
        waitFor("entry:Code reviews")
        compose.onNodeWithTag("entry:Code reviews").performClick()
        waitFor("title")
        assertTrue("a note without a website shows its letter", !compose.exists("tileIcon"))
        shot("icon", "01-note-before")
        compose.onNodeWithTag("edit").performClick()
        waitFor("addNoteWebsite")
        compose.onNodeWithTag("addNoteWebsite").performScrollTo().performClick()
        waitFor("edit:urls:0")
        compose.onNodeWithTag("edit:urls:0").performTextInput("github.com")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        compose.waitUntil(30_000) { compose.exists("tileIcon") }
        shot("icon", "02-note-with-github")
        compose.onNodeWithTag("back").performClick()
        waitFor("entries")
        compose.waitUntil(30_000) { compose.onAllNodes(hasTestTag("tileIcon"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        shot("icon", "03-list-with-github")
        compose.onNodeWithTag("entry:Code reviews").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("removeWebsite:0")
        compose.onNodeWithTag("removeWebsite:0").performScrollTo().performClick()
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        compose.waitUntil(10_000) { !compose.exists("tileIcon") }
        shot("icon", "04-note-after-removing")
    }

    @Test
    fun enterContinuesAMarkdownListFromEveryKeyboardAndLeavesPastedTextAlone() {
        val notes = compose.onNodeWithTag("edit:notes")
        fun write(text: String, at: Int = text.length) {
            notes.performTextReplacement(text)
            notes.performTextInputSelection(TextRange(at))
        }
        fun committed(text: String, at: Int = text.length): String {
            write(text, at)
            notes.performTextInput("\n")
            return typed("edit:notes")
        }
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("add")
            compose.onNodeWithTag("add").performClick()
            waitFor("kind:Secure note")
            compose.onNodeWithTag("kind:Secure note").performClick()
            waitFor("edit:notes")
            compose.onNodeWithTag("edit:title").performTextInput("Trip to Rome $folder")
            assertEquals("- [x] Passport\n- [ ] ", committed("- [x] Passport"))
            assertEquals("1. Flights\n2. ", committed("1. Flights"))
            assertEquals("  * Hotel\n  * ", committed("  * Hotel"))
            assertEquals("- milk\n", committed("- milk\n- "))
            assertEquals("- Passport\n- Visa", committed("- Passport Visa", 10))
            assertEquals("plain line\n", committed("plain line"))
            assertEquals("```\n- inside code\n", committed("```\n- inside code"))

            write("3. Tickets")
            notes.performTextInputSelection(TextRange(5, 10))
            notes.performTextInput("\n")
            assertEquals("Enter replaces the selection and goes on with the list", "3. Ti\n4. ", typed("edit:notes"))

            write("- milk")
            notes.performTextInput("\n- pasted\n")
            assertEquals("a pasted text is never touched", "- milk\n- pasted\n", typed("edit:notes"))

            write("- [x] Passport")
            device.pressEnter()
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] " }
            device.executeShellCommand("input text Visa")
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa" }
            device.pressEnter()
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa\n- [ ] " }
            device.pressKeyCode(KeyEvent.KEYCODE_Z, KeyEvent.META_CTRL_ON)
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa" }
            device.pressEnter()
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa\n- [ ] " }
            device.pressEnter()
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa\n" }
            device.executeShellCommand("input text Hotel")
            compose.waitUntil(5_000) { typed("edit:notes") == "- [x] Passport\n- [ ] Visa\nHotel" }
            device.pressBack()
            shot(folder, "05-list-continued")

            compose.onNodeWithTag("optionMarkdown").performScrollTo().performClick()
            assertEquals("with Markdown off Enter is a plain new line", "- milk\n", committed("- milk"))
            compose.onNodeWithTag("cancel").performClick()
            waitFor("discard")
            compose.onNodeWithTag("discard").performClick()
            waitFor("add")
        }
    }

    private companion object {
        const val MULTI_LINE = 0x20000
        const val NO_ENTER_ACTION = 0x40000000
        const val VARIATION_MASK = 0xff0
        const val VARIATION_PASSWORD = 0x80
        const val AUTO_CORRECT = 0x8000
    }
}
