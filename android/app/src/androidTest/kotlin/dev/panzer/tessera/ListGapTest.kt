package dev.panzer.tessera

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import java.util.Locale
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class ListGapTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val device = UiDevice.getInstance(instrumentation)
    private val compose = createAndroidComposeRule<MainActivity>()
    private val password = "correct horse battery"

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun bounds(tag: String): Rect = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot

    private fun density() = compose.density.density

    private fun createGroup(name: String): String = runBlocking { app.vault.createGroup(name) }

    private fun createLogin(title: String, username: String, group: String? = null): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(FieldValue("title", title, false), FieldValue("username", username, false), FieldValue("password", "test-secret-1", true)),
            group,
        )
    }

    private fun createCard(title: String, group: String? = null): String = runBlocking {
        app.vault.create(
            Kind.CARD,
            listOf(
                FieldValue("title", title, false),
                FieldValue("card.holder", "Alex Morgan", false),
                FieldValue("card.number", "4111111111111111", true),
                FieldValue("card.expiry", "0829", false),
            ),
            group,
        )
    }

    private fun freshVault() {
        runBlocking { if (app.vault.stage.value != Stage.Unpaired) runCatching { app.reset(password) } }
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(password, "List gap phone")
            app.vault.enter()
        }
        instrumentation.runOnMainSync {
            app.filters.query.value = ""
            app.filters.group.value = ALL_GROUPS
            app.filters.tag.value = null
        }
    }

    private fun fillFixture() {
        val work = createGroup("Work")
        val personal = createGroup("Личное")
        createLogin("Attachment login", "files@example.com", work)
        createLogin("Bare login", "bare@example.com")
        createCard("Card Name", work)
        createLogin("fallback.example", "me@fallback.example")
        createLogin("Mail — Josué", "josé@example.com", work)
        createLogin("My Identity", "identity@example.com")
        createLogin("Secure note — 秘密", "secret@example.com", personal)
        createLogin("Two passkeys", "two@example.com")
    }

    private fun leaveNoVault() {
        runBlocking { runCatching { app.reset(password) } }
        runBlocking { app.settings.setSetupSeen(0) }
    }

    private fun rows(): List<SemanticsNode> {
        val matcher = SemanticsMatcher("entry row") {
            it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("entry:") == true
        }
        return compose.onAllNodes(matcher and hasAnyAncestor(hasTestTag("entries")), useUnmergedTree = true).fetchSemanticsNodes().sortedBy { it.boundsInRoot.top }
    }

    private fun assertNoGap() {
        val visible = rows()
        assertTrue("rows are shown, tree:\n" + compose.onRoot().printToString(), visible.isNotEmpty())
        assertNoEmptyState()
        val tabs = bounds("groupPills")
        val first = visible.first().boundsInRoot
        val gap = (first.top - tabs.bottom) / density()
        val search = bounds("search")
        assertTrue("search sits above the tabs: ${search.bottom} <= ${tabs.top}", search.bottom <= tabs.top + density())
        assertTrue("the tabs sit right above the first row, gap is ${gap}dp, tree:\n" + compose.onRoot().printToString(), gap in -2f..16f)
    }

    private fun assertNoEmptyState() {
        val inList = hasAnyAncestor(hasTestTag("entries"))
        listOf("emptyVault", "emptyGroup", "empty").forEach { tag ->
            val nodes = compose.onAllNodes(hasTestTag(tag) and inList, useUnmergedTree = true).fetchSemanticsNodes().size
            assertTrue("no \"$tag\" while there are rows, tree:\n" + compose.onRoot().printToString(), nodes == 0)
        }
        val texts = listOf("No passwords yet", "Nothing here yet", "Nothing in General yet", "Nothing matches")
        texts.forEach { text ->
            val nodes = compose.onAllNodes(hasText(text, substring = true) and inList, useUnmergedTree = true).fetchSemanticsNodes().size
            assertTrue("no empty-state text \"$text\" while there are rows, tree:\n" + compose.onRoot().printToString(), nodes == 0)
        }
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        Thread.sleep(350)
        val folder = "/sdcard/Download/list-gap-shots"
        device.executeShellCommand("mkdir -p $folder")
        device.executeShellCommand("screencap -p $folder/${Locale.getDefault().language}-$name.png")
    }

    @Test
    fun emptyStateLeavesWhenTheFirstImportFillsTheVault() {
        freshVault()
        try {
            waitFor("entries")
            waitFor("emptyVault")
            assertTrue("an empty vault shows no rows", rows().isEmpty())
            fillFixture()
            waitFor("entry:Attachment login")
            waitGone("emptyVault")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun anEmptyGroupPageShowsItsOwnStateAndLetsTheRowsIn() {
        freshVault()
        try {
            waitFor("emptyVault")
            val group = createGroup("Empty")
            waitFor("group:Empty")
            compose.onNodeWithTag("group:Empty").performClick()
            waitFor("emptyGroup")
            assertTrue("the vault empty state is gone from the group page", !compose.exists("emptyVault"))
            assertTrue("an empty group shows no rows", rows().isEmpty())
            assertTrue(
                "the group page shows the group message",
                compose.onAllNodes(hasText("Nothing here yet", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty(),
            )
            createLogin("Group login", "group@example.com", group)
            waitFor("entry:Group login")
            waitGone("emptyGroup")
            compose.waitForIdle()
            assertNoGap()
            createGroup("Second")
            waitFor("group:Second")
            compose.onNodeWithTag("group:Second").performClick()
            waitFor("emptyGroup")
            assertTrue("no vault empty state on a group page", !compose.exists("emptyVault"))
            compose.onNodeWithTag("group:all").performClick()
            waitFor("entries")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun searchWithNoResultsLeavesTheListCleanWhenCleared() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            compose.onNodeWithTag("search").performTextInput("zzzz")
            waitFor("empty")
            compose.waitUntil(5_000) { rows().isEmpty() }
            assertTrue("search shows its own message", compose.onAllNodes(hasText("Nothing matches", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            assertTrue("no vault empty state during search", !compose.exists("emptyVault"))
            compose.onNodeWithTag("search").performTextClearance()
            waitFor("entry:Attachment login")
            waitGone("empty")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun trashShowsItsOwnStateOnlyWhenItIsEmpty() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            val trashed = runBlocking { app.vault.entries.value.first { it.title == "Bare login" }.id }
            runBlocking { app.vault.trash(trashed) }
            waitGone("entry:Bare login")
            compose.onNodeWithTag("settings").performClick()
            waitFor("trashList")
            compose.onNodeWithTag("trashList").performScrollTo().performClick()
            waitFor("restore:Bare login")
            assertTrue("a trash with entries has no empty message", !compose.exists("trashEmpty"))
            compose.onNodeWithTag("purge:Bare login").performClick()
            waitFor("confirmPurge")
            compose.onNodeWithTag("confirmPurge").performClick()
            waitFor("trashEmpty")
            waitGone("restore:Bare login")
            compose.onNodeWithTag("back").performClick()
            waitFor("trashList")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun theListStaysTightAfterReturningFromAnotherScreen() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            compose.onNodeWithTag("entry:Bare login").performClick()
            waitFor("title")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
            waitGone("title")
            compose.waitForIdle()
            assertNoGap()
            compose.onNodeWithTag("settings").performClick()
            waitFor("trashList")
            compose.onNodeWithTag("back").performClick()
            waitFor("entries")
            waitGone("trashList")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun unlockPutsTheRowsRightUnderTheTabs() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            compose.onNodeWithTag("lock").performClick()
            waitFor("password")
            compose.onNodeWithTag("password").performTextInput(password)
            compose.onNodeWithTag("password").performImeAction()
            waitFor("entries")
            waitFor("entry:Attachment login")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun onboardingImportWithTheSetupScreenShowsTheRowsRightUnderTheTabs() {
        runBlocking { if (app.vault.stage.value != Stage.Unpaired) runCatching { app.reset(password) } }
        runBlocking {
            app.settings.setSetupSeen(0)
            app.vault.createVault(password, "Import phone")
        }
        instrumentation.runOnMainSync {
            app.filters.query.value = ""
            app.filters.group.value = ALL_GROUPS
            app.filters.tag.value = null
        }
        try {
            fillFixture()
            runBlocking { app.vault.enter() }
            compose.waitUntil(30_000) { compose.exists("setup") || compose.exists("entries") }
            if (compose.exists("setup")) {
                waitFor("setupDone")
                compose.onNodeWithTag("setupDone").performScrollTo().performClick()
            }
            waitFor("entries")
            waitFor("entry:Attachment login")
            compose.waitForIdle()
            assertNoGap()
        } finally {
            leaveNoVault()
        }
    }

    @Test
    fun lockAndUnlockWhileTheListIsShownKeepsItTight() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            repeat(3) {
                runBlocking {
                    app.vault.lock()
                    app.vault.unlock(password)
                    app.vault.enter()
                }
                waitFor("entries")
                waitFor("entry:Attachment login")
                compose.waitForIdle()
                assertNoGap()
            }
        } finally {
            leaveNoVault()
        }
    }

    private fun flickLeft() {
        compose.onNodeWithTag("entries").performTouchInput { swipe(Offset(width - 60f, height / 2f), Offset(width - 190f, height / 2f), durationMillis = 200) }
        compose.waitForIdle()
    }

    @Test
    fun aSwipeToFewEntriesAndRotationKeepTheRowsRightUnderTheTabs() {
        freshVault()
        try {
            fillFixture()
            waitFor("entry:Attachment login")
            waitFor("groupPills")
            val before = app.filters.group.value
            flickLeft()
            compose.waitUntil(5_000) { app.filters.group.value != before }
            compose.waitUntil(5_000) { rows().isNotEmpty() }
            compose.waitForIdle()
            assertNoGap()
            val first = app.filters.group.value
            flickLeft()
            compose.waitUntil(5_000) { app.filters.group.value != first }
            compose.waitUntil(5_000) { rows().isNotEmpty() }
            compose.waitForIdle()
            assertNoGap()
            device.setOrientationLeft()
            device.waitForIdle()
            waitFor("entries")
            compose.waitUntil(30_000) { rows().isNotEmpty() }
            compose.waitForIdle()
            assertNoGap()
            device.setOrientationNatural()
            device.waitForIdle()
            waitFor("entries")
            compose.waitUntil(30_000) { rows().isNotEmpty() }
            compose.waitForIdle()
            assertNoGap()
        } finally {
            device.setOrientationNatural()
            device.waitForIdle()
            leaveNoVault()
        }
    }

    @Test
    fun captureShots() {
        val prompts = setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
        val declined = runBlocking { app.settings.values.first().declined }
        runBlocking { app.settings.decline(prompts) }
        freshVault()
        try {
            waitFor("entries")
            waitFor("emptyVault")
            shot("empty")
            fillFixture()
            waitFor("entry:Attachment login")
            waitGone("emptyVault")
            compose.waitForIdle()
            assertNoGap()
            shot("list")
        } finally {
            leaveNoVault()
            runBlocking {
                app.settings.forgetDeclined(prompts)
                if (declined.isNotEmpty()) app.settings.decline(declined)
            }
        }
    }
}
