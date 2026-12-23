package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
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
class SparseEntriesShotsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val size = if (app.resources.configuration.fontScale > 1f) "large" else "default"
    private val shots = "/sdcard/Download/wave-8-w10-sparse/$size"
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

    private fun capture(folder: String, name: String) {
        Thread.sleep(500)
        device.executeShellCommand("mkdir -p $shots/$folder")
        device.executeShellCommand("screencap -p $shots/$folder/$name.png")
    }

    private fun setTheme(mode: ThemeMode) {
        runBlocking { app.settings.setTheme(mode) }
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while (((app.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) != night) {
            assertTrue("the $mode theme did not apply", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        Thread.sleep(300)
    }

    private fun open(title: String) {
        waitFor("entries")
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:$title"))
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("title")
    }

    private fun create(kind: Kind, vararg fields: Pair<String, String>) = runBlocking {
        app.vault.create(kind, fields.map { (name, value) -> FieldValue(name, value, name in SECRET) }, null)
    }

    private fun fixture() {
        create(Kind.LOGIN, "title" to "Only a title")
        create(Kind.LOGIN, "title" to "Bank PIN login", "password" to "violet-harbor-27")
        create(Kind.LOGIN, "title" to "Router admin", "username" to "admin")
        create(Kind.LOGIN, "title" to "Netflix", "urls" to "https://www.netflix.com")
        create(Kind.LOGIN, "title" to "Stadtwerke München Kundenportal für Strom, Gas und Fernwärme", "username" to "anna.schmidt@example.com", "password" to "quiet-lantern-81")
        create(Kind.NOTE, "title" to "Locker code", "notes" to "Gym locker 214, code 4071")
        create(Kind.NOTE, "title" to "Empty note")
        create(Kind.CARD, "title" to "Debit card", "card.number" to "4000056655665556")
        create(Kind.LOGIN, "title" to "Wi-Fi Guest", "username" to "Guest", "urls" to "androidapp://com.android.settings")
    }

    @Test
    fun captureSparseEntries() {
        fixture()
        val titles = listOf("Only a title", "Bank PIN login", "Router admin", "Netflix", "Stadtwerke München Kundenportal für Strom, Gas und Fernwärme", "Locker code", "Empty note", "Debit card", "Wi-Fi Guest")
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            waitFor("entry:Only a title")
            capture(folder, "01-list")
            instrumentation.runOnMainSync { app.filters.query.value = "n" }
            waitFor("clearSearch")
            capture(folder, "02-search")
            instrumentation.runOnMainSync { app.filters.query.value = "" }
            titles.forEachIndexed { index, title ->
                open(title)
                capture(folder, "%02d-details-%s".format(index + 3, title.take(12).replace(Regex("[^A-Za-z]"), "")))
                compose.onNodeWithTag("back").performClick()
            }
            open("Only a title")
            compose.onNodeWithTag("edit").performClick()
            waitFor("edit:title")
            capture(folder, "12-editor-title-only")
            compose.onNodeWithTag("cancel").performClick()
            waitFor("title")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
        }
    }

    private companion object {
        val SECRET = setOf("password", "card.number", "card.cvv", "card.pin")
    }
}
