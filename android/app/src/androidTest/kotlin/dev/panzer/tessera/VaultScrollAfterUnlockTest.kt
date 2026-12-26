package dev.panzer.tessera

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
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
class VaultScrollAfterUnlockTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()

    private var setupSeen = 0

    private val unlocked = object : ExternalResource() {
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

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitDisplayed(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) {
                runCatching {
                    compose.onNodeWithTag(tag, useUnmergedTree = true).assertIsDisplayed()
                    true
                }.getOrDefault(false)
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" was not displayed, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun scrolled(): Float =
        compose.onNodeWithTag("entries").fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange].value()

    private fun rows(): Int =
        compose.onNodeWithTag("entries").fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount

    private fun login(title: String, group: String? = null) = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", title, false),
                FieldValue("username", "scroll@example.com", false),
                FieldValue("password", "scroll-pass-1", true),
            ),
            group,
        )
    }

    private fun scrollTo(index: Int, count: Int) {
        compose.waitUntil(15_000) { compose.exists("entries") && rows() >= count }
        compose.onNodeWithTag("entries").performScrollToIndex(index)
        compose.waitForIdle()
        assertTrue("the list did not scroll", scrolled() > 0f)
    }

    private fun unlockWithPassword() {
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entries")
    }

    private fun assertAtTheTop(newest: String) {
        waitDisplayed("entry:$newest")
        compose.waitForIdle()
        assertEquals("the list opened scrolled down", 0f, scrolled())
    }

    @Test
    fun unlockStartsTheAllListAtTheTop() {
        for (index in 1..30) login("Scroll %02d".format(index))
        scrollTo(29, 30)

        runBlocking { app.vault.lock() }
        unlockWithPassword()
        assertAtTheTop("Scroll 30")
    }

    @Test
    fun unlockStartsAGroupListAtTheTop() {
        val group = runBlocking {
            app.vault.groups.value.firstOrNull { it.name == "Scroll group" }?.let { app.vault.deleteGroup(it.id) }
            app.vault.createGroup("Scroll group")
        }
        try {
            for (index in 1..30) login("Grouped %02d".format(index), group)
            waitFor("group:Scroll group")
            compose.onNodeWithTag("group:Scroll group").performClick()
            waitDisplayed("entry:Grouped 30")
            scrollTo(29, 30)

            runBlocking { app.vault.lock() }
            unlockWithPassword()
            assertAtTheTop("Grouped 30")
        } finally {
            runBlocking { runCatching { app.vault.deleteGroup(group) } }
        }
    }

    @Test
    fun unlockAfterTheScreenWasRebuiltWhileLockedStartsAtTheTop() {
        for (index in 1..30) login("Rebuilt %02d".format(index))
        scrollTo(29, 30)

        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        instrumentation.runOnMainSync { app.vault.lock() }
        compose.activityRule.scenario.recreate()
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        unlockWithPassword()
        assertAtTheTop("Rebuilt 30")
    }

    @Test
    fun scrollIsKeptWhenOpeningAnEntryAndComingBack() {
        for (index in 1..30) login("Keep %02d".format(index))
        scrollTo(15, 30)
        val position = scrolled()
        waitDisplayed("entry:Keep 15")
        compose.onNodeWithTag("entry:Keep 15").performClick()
        waitFor("back")
        compose.onNodeWithTag("back").performClick()
        waitFor("entries")
        compose.waitForIdle()
        assertEquals("coming back from an entry moved the list", position, scrolled(), 1f)
    }
}
