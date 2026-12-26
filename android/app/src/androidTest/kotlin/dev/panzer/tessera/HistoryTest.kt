package dev.panzer.tessera

import android.content.res.Configuration
import android.text.format.DateUtils
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.printToString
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
class HistoryTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val size = if (app.resources.configuration.fontScale > 1f) "large" else "default"
    private val shots = "/sdcard/Download/wave-9-history/$size"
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

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun shot(folder: String, name: String) {
        compose.waitForIdle()
        Thread.sleep(400)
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

    private fun openVersion(index: Int) {
        waitFor("versions")
        compose.onNodeWithTag("versions").performScrollToNode(hasTestTag("version:$index"))
        compose.onNodeWithTag("version:$index").performClick()
    }

    private fun value(name: String, value: String, protected: Boolean = false) = FieldValue(name, value, protected)

    private fun createWithTenVersions(): String = runBlocking {
        val vault = app.vault
        val id = vault.create(Kind.LOGIN, listOf(value("title", "Figma"), value("username", "anna"), value("password", "violet-harbor-27", true)), null)
        vault.update(id, listOf(value("password", "quiet-lantern-81", true), value("urls", "https://www.figma.com")), null)
        vault.update(id, listOf(value("notes", "# Team account\n\n- **Owner:** Anna\n- Billing in March")), null)
        vault.update(id, listOf(value("custom.Recovery code", "4071-2214", true)), null)
        vault.update(id, listOf(value("username", "anna.schmidt@example.com")), null)
        vault.update(id, listOf(value("title", "Figma Team"), value("password", "copper-river-55", true)), null)
        vault.update(id, listOf(value("urls", "")), null)
        vault.update(id, listOf(value("notes", "# Team account\n\n- **Owner:** Anna Schmidt, design lead for the whole Berlin office and everything that comes with it\n- Billing in April")), null)
        vault.update(id, listOf(value("password", "amber-meadow-12", true)), null)
        vault.update(id, listOf(value("username", "anna@example.com"), value("urls", "https://figma.com")), null)
        vault.update(id, listOf(value("password", "silver-harbor-90", true)), null)
        id
    }

    @Test
    fun theHistoryNamesWhatEachSaveChangedAndHighlightsItInTheVersion() {
        val id = createWithTenVersions()
        assertEquals(10, runBlocking { app.vault.history(id) }.size)
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:Figma Team")
            compose.onNodeWithTag("entry:Figma Team").performClick()
            waitFor("history")
            compose.onNodeWithTag("history").performScrollTo().performClick()
            waitFor("versionNow")
            val passwordChanged = app.getString(R.string.history_changed_list, app.getString(R.string.field_password))
            assertTrue("the current state names the latest save", compose.onRoot(useUnmergedTree = true).printToString().contains(passwordChanged))
            assertTrue("the newest version names its save: ${text("versionChanges:0")}", text("versionChanges:0").startsWith(app.getString(R.string.history_changed_list, app.getString(R.string.field_username))))
            val until = DateUtils.formatDateTime(compose.activity, runBlocking { app.vault.history(id) }.maxOf { it.millis }.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME)
            assertTrue("a version says until when it was in use", compose.onRoot(useUnmergedTree = true).printToString().contains(app.getString(R.string.history_until, until)))
            shot(folder, "01-history-list")
            openVersion(0)
            waitFor("versionDetails")
            assertTrue("the changed login is highlighted", compose.exists("changedField:username"))
            assertTrue("the added website is highlighted", compose.exists("changedField:urls"))
            assertTrue("an unchanged password is not", compose.exists("versionField:password"))
            shot(folder, "02-version-login-and-website")
            compose.onNodeWithTag("back").performClick()
            openVersion(3)
            waitFor("versionDetails")
            assertTrue("a cleared website is listed as removed", compose.exists("removedField:urls"))
            shot(folder, "03-version-removed")
            compose.onNodeWithTag("back").performClick()
            openVersion(4)
            waitFor("versionDetails")
            assertTrue("the renamed title is highlighted", compose.exists("changedField:title"))
            assertTrue(compose.exists("changedField:password"))
            shot(folder, "04-version-two-changes")
            compose.onNodeWithTag("back").performClick()
            openVersion(9)
            waitFor("versionDetails")
            assertEquals("the oldest kept version has nothing to compare with", app.getString(R.string.history_first), text("versionSummary"))
            shot(folder, "05-version-oldest")
            compose.onNodeWithTag("back").performClick()
            waitFor("versions")
            compose.onNodeWithTag("back").performClick()
            waitFor("title")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
        }
    }

    @Test
    fun aMarkdownNoteInAnOpenedVersionLooksLikeItsDetails() {
        val id = runBlocking {
            val vault = app.vault
            val created = vault.create(Kind.NOTE, listOf(value("title", "Team plan"), value("notes", "# Team account\n\n- [ ] Invite Anna\n- **Owner:** Alex")), null)
            vault.update(created, listOf(value("notes", "# Team account\n\n- [x] Invite Anna\n- **Owner:** Anna Schmidt\n\nSee [the wiki](https://example.com/wiki)")), null)
            vault.update(created, listOf(value("title", "Team plan 2027")), null)
            created
        }
        assertTrue(runBlocking { app.vault.item(id) }.markdown)
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:Team plan 2027")
            compose.onNodeWithTag("entry:Team plan 2027").performClick()
            waitFor("history")
            compose.onNodeWithTag("history").performScrollTo().performClick()
            openVersion(0)
            waitFor("versionDetails")
            assertTrue("the changed note is rendered and highlighted as a whole", compose.exists("changedField:notes"))
            val shown = compose.onRoot(useUnmergedTree = true).printToString()
            assertTrue("the heading is rendered, not its source", shown.contains("Team account") && !shown.contains("# Team account"))
            assertTrue("bold text is rendered, not its source", !shown.contains("**Owner:**"))
            shot(folder, "06-version-markdown-note")
            compose.onNodeWithTag("back").performClick()
            waitFor("versions")
            compose.onNodeWithTag("back").performClick()
            waitFor("title")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
        }
    }
}
