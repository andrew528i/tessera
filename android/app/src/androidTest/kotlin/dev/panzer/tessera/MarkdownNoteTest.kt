package dev.panzer.tessera

import android.content.ClipDescription
import android.content.ClipboardManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.parseInline
import dev.panzer.tessera.ui.plainSpans
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
class MarkdownNoteTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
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

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun shown(text: String) =
        compose.onAllNodes(hasText(text, substring = true, ignoreCase = false), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { shown(text) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$text\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun previewShown(text: String) =
        compose.onAllNodes(hasText(text, substring = true) and hasAnyAncestor(hasTestTag("mdPreview")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun createNote(title: String, notes: String): String = runBlocking {
        app.vault.create(Kind.NOTE, listOf(FieldValue("title", title, false), FieldValue("notes", notes, false)), null)
    }

    private fun open(title: String) {
        waitFor("entry:$title")
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("title")
    }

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

    private fun option(id: String): String? = runBlocking { app.vault.item(id).options.firstOrNull { it.name == "option.markdown" }?.value }

    @Test
    fun aMarkdownNoteRendersFormattedAndAPlainNoteStaysPlain() {
        val source = "# Trip plan\n\n- [x] tickets\n- [ ] hotel\n\n1. first\n2. second\n\n**bold** and *italic* and `code`\n\n[site](https://example.com)\n\n| City | Day |\n| --- | --- |\n| Rome | 1 |\n\n```kotlin\nval x = 1\n```"
        val id = createNote("Trip", source)
        assertEquals("auto", option(id))
        open("Trip")
        waitFor("noteMarkdown")
        compose.onNodeWithTag("noteMarkdown").assertIsDisplayed()
        waitForText("Trip plan")
        assertFalse("the raw heading marker is not shown", shown("# Trip plan"))
        assertTrue(compose.exists("md:heading"))
        assertTrue(compose.exists("md:list"))
        assertTrue(compose.exists("md:checked"))
        assertTrue(compose.exists("md:unchecked"))
        compose.onNode(hasTestTag("md:heading") and isHeading(), useUnmergedTree = true).assertExists()
        val checks = compose.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Checkbox), useUnmergedTree = true).fetchSemanticsNodes()
        assertTrue("checklist items give screen readers a checkbox role", checks.isNotEmpty())
        assertTrue(compose.exists("md:table"))
        waitForText("Rome")
        waitForText("first")
        waitForText("tickets")
        assertTrue(compose.exists("md:code"))
        val code = compose.onNodeWithTag("md:code", useUnmergedTree = true).fetchSemanticsNode()
        val codeText = code.config[SemanticsProperties.Text].joinToString("") { it.text }
        assertEquals("val x = 1", codeText)

        val paragraph = compose.onAllNodesWithTag("md:paragraph", useUnmergedTree = true).fetchSemanticsNodes()
            .first { node -> node.config[SemanticsProperties.Text].any { it.text.contains("bold and italic and code") } }
            .config[SemanticsProperties.Text].single()
        assertTrue("bold is styled", paragraph.spanStyles.any { it.item.fontWeight == FontWeight.Bold })
        assertTrue("italic is styled", paragraph.spanStyles.any { it.item.fontStyle == FontStyle.Italic })
        assertTrue("code is monospace", paragraph.spanStyles.any { it.item.fontFamily != null })

        compose.onNodeWithTag("mdCopyRaw").performScrollTo().performClick()
        compose.waitUntil(10_000) { clipboard() == source }
        compose.onNodeWithTag("mdCopyRendered").performScrollTo().performClick()
        compose.waitUntil(10_000) {
            clipboard()?.let {
                it.contains("Trip plan") && it.contains("tickets") && it.contains("site (https://example.com)") &&
                    !it.contains("**") && !it.contains("# Trip") && !it.contains("- [x]") && !it.contains("|")
            } == true
        }
        assertTrue("the rendered note keeps the Note label", shown("Note"))
        assertTrue("the rendered note keeps the one-tap copy icon", compose.exists("mdCopyIcon"))

        assertFalse(compose.exists("mdLinkDialog"))
        val linkNode = compose.onAllNodes(hasTestTag("md:paragraph") and hasText("site", substring = true), useUnmergedTree = true)
        linkNode[0].performScrollTo().performClick()
        waitFor("mdLinkDialog")
        val target = compose.onNodeWithTag("mdLinkTarget", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }
        assertEquals("https://example.com", target)
        compose.onNodeWithTag("mdLinkCancel").performClick()
        waitGone("mdLinkDialog")

        compose.onNodeWithTag("back").performClick()
        val plain = createNote("Plain", "Buy milk")
        open("Plain")
        waitFor("field:notes")
        assertFalse("a plain note is not rendered as Markdown", compose.exists("noteMarkdown"))
        waitForText("Buy milk")
        assertEquals(null, option(plain))
    }

    @Test
    fun theEditorOptionsSwitchTurnsMarkdownOffAndTheChoiceSticks() {
        val id = createNote("Plan", "# Trip\n- tickets")
        open("Plan")
        waitFor("noteMarkdown")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        waitFor("optionMarkdown")
        compose.onNodeWithTag("optionMarkdown").assertIsOn()
        assertTrue("an auto-detected note is marked as detected", compose.exists("optionMarkdownDetected"))

        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitFor("mdPreview")
        compose.waitUntil(15_000) { previewShown("Trip") }
        assertFalse("the preview shows formatted Markdown, not the source", previewShown("# Trip"))
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitGone("mdPreview")

        compose.onNodeWithTag("optionMarkdown").performScrollTo().performClick()
        compose.onNodeWithTag("optionMarkdown").assertIsOff()
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitFor("mdPreview")
        assertTrue("the preview is plain when the switch is off", compose.exists("mdPreviewPlain"))
        assertTrue("the preview shows the source while off", previewShown("# Trip"))
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitGone("mdPreview")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        compose.waitUntil(15_000) { compose.exists("field:notes") && !compose.exists("noteMarkdown") }
        waitForText("# Trip")
        assertEquals("off", option(id))

        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("optionMarkdown").assertIsOff()
        compose.onNodeWithTag("edit:notes").performScrollTo().performTextInput("\n- more")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        compose.waitUntil(15_000) { compose.exists("field:notes") && !compose.exists("noteMarkdown") }
        assertEquals("the user's off is not overwritten by detection", "off", option(id))

        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("optionMarkdown").performScrollTo().performClick()
        compose.onNodeWithTag("optionMarkdown").assertIsOn()
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        waitFor("noteMarkdown")
        waitForText("Trip")
        assertEquals("on", option(id))
    }

    @Test
    fun theSwitchFollowsTheTextLiveAndTogglingBackToDetectedStoresNothing() {
        createNote("Draft", "Buy milk")
        open("Draft")
        waitFor("field:notes")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("optionMarkdown").assertIsOff()
        compose.onNodeWithTag("edit:notes").performScrollTo().performTextInput("\n# Trip plan")
        compose.waitUntil(10_000) { runCatching { compose.onNodeWithTag("optionMarkdown").assertIsOn() }.isSuccess }
        assertTrue("live detection shows the detected hint", compose.exists("optionMarkdownDetected"))
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitFor("mdPreview")
        compose.waitUntil(15_000) { previewShown("Trip plan") }
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        waitFor("noteMarkdown")
        assertEquals("saving an untouched live detection leaves it automatic", "auto", option(app.vault.entries.value.first { it.title == "Draft" }.id))

        val id = app.vault.entries.value.first { it.title == "Draft" }.id
        compose.onNodeWithTag("back").performClick()
        open("Draft")
        waitFor("noteMarkdown")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        waitFor("optionMarkdown")
        compose.onNodeWithTag("optionMarkdown").assertIsOn()
        assertTrue(compose.exists("optionMarkdownDetected"))
        compose.onNodeWithTag("optionMarkdown").performScrollTo().performClick()
        compose.onNodeWithTag("optionMarkdown").assertIsOff()
        compose.onNodeWithTag("optionMarkdown").performClick()
        compose.onNodeWithTag("optionMarkdown").assertIsOn()
        assertTrue("back at the detected state the hint returns", compose.exists("optionMarkdownDetected"))
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        waitFor("noteMarkdown")
        assertEquals("toggling back to the detected state stores no explicit value", "auto", option(id))
    }

    @Test
    fun aProtectedMarkdownNoteCopiesAsSensitive() {
        createNote("Secret note", "# Secret\n- code")
        runBlocking {
            val id = app.vault.entries.value.first { it.title == "Secret note" }.id
            app.vault.update(id, listOf(FieldValue("notes", "# Secret\n- code", true)), null)
        }
        open("Secret note")
        waitFor("noteMarkdown")
        compose.onNodeWithTag("mdCopyRaw").performScrollTo().performClick()
        compose.waitUntil(10_000) { clipboard()?.contains("# Secret") == true }
        var sensitive = false
        instrumentation.uiAutomation.adoptShellPermissionIdentity("android.permission.READ_CLIPBOARD_IN_BACKGROUND")
        try {
            instrumentation.runOnMainSync {
                sensitive = app.getSystemService(ClipboardManager::class.java).primaryClipDescription?.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) == true
            }
        } finally {
            instrumentation.uiAutomation.dropShellPermissionIdentity()
        }
        assertTrue("a protected note copy keeps the protected flag", sensitive)
        compose.onNodeWithTag("mdCopyRendered").performScrollTo().performClick()
        compose.waitUntil(10_000) { clipboard()?.contains("Secret") == true && !clipboard()!!.contains("# Secret") }
        compose.onNodeWithTag("back").performClick()
    }

    @Test
    fun previewAndLinkDialogSurviveActivityRecreation() {
        createNote("Rotate", "# Trip\n- one\n\nSee [site](https://example.com)")
        open("Rotate")
        waitFor("noteMarkdown")
        compose.onAllNodes(hasTestTag("md:paragraph") and hasText("site", substring = true), useUnmergedTree = true)[0].performScrollTo().performClick()
        waitFor("mdLinkDialog")
        compose.activityRule.scenario.recreate()
        waitFor("mdLinkDialog")
        compose.onNodeWithTag("mdLinkCancel").performClick()
        waitGone("mdLinkDialog")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:notes")
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitFor("mdPreview")
        compose.activityRule.scenario.recreate()
        waitFor("mdPreview")
        compose.onNodeWithTag("previewToggle").performScrollTo().performClick()
        waitGone("mdPreview")
    }

    @Test
    fun linkTargetsWithoutAWebSchemeOfferCopyInsteadOfOpen() {
        val spans = parseInline("[mail](mailto:me@example.com)")
        assertEquals("mail (mailto:me@example.com)", plainSpans(spans))
        createNote("Mail note", "[me](mailto:me@example.com)")
        open("Mail note")
        waitFor("noteMarkdown")
        compose.onAllNodes(hasTestTag("md:paragraph") and hasText("me", substring = true), useUnmergedTree = true)[0].performScrollTo().performClick()
        waitFor("mdLinkDialog")
        compose.onNodeWithTag("mdLinkOpen").assertDoesNotExist()
        assertTrue("a non-web link shows a plain Link title", shown("Link"))
        compose.onNodeWithTag("mdLinkCopy").performClick()
        compose.waitUntil(10_000) { clipboard() == "mailto:me@example.com" }
        waitGone("mdLinkDialog")
        compose.onNodeWithTag("back").performClick()

        createNote("Site note", "See [venue](example.com/venue) here")
        open("Site note")
        waitFor("noteMarkdown")
        compose.onAllNodes(hasTestTag("md:paragraph") and hasText("venue", substring = true), useUnmergedTree = true)[0].performScrollTo().performClick()
        waitFor("mdLinkDialog")
        val target = compose.onNodeWithTag("mdLinkTarget", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }
        assertEquals("https://example.com/venue", target)
        assertTrue("a scheme-less link can be opened like a URL", compose.exists("mdLinkOpen"))
        compose.onNodeWithTag("mdLinkCancel").performClick()
        waitGone("mdLinkDialog")
    }
}
