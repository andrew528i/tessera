package dev.panzer.tessera

import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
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
class GroupEntriesTest {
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
                if (app.vault.stage.value == Stage.Unpaired) {
                    app.vault.pair(link!!, "Emulator")
                }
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

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun shown(text: String) = compose.onAllNodes(hasText(text, substring = true, ignoreCase = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun shownIn(text: String, row: String) =
        compose.onAllNodes(hasText(text) and hasAnyAncestor(hasTestTag(row)), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String, millis: Long = 10_000) {
        try {
            compose.waitUntil(millis) { shown(text) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$text\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun login(title: String, username: String, secret: String, group: String? = null): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(FieldValue("title", title, false), FieldValue("username", username, false), FieldValue("password", secret, true)),
            group,
        )
    }

    private fun hold(tag: String) {
        compose.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("holdMenu", millis = 5_000)
    }

    private fun deleted(vararg ids: String) = runBlocking {
        ids.forEach { runCatching { app.vault.deleteGroup(it) } }
    }

    @Test
    fun holdingEachKindOfGroupOffersTheRightChoices() {
        val group = runBlocking { app.vault.createGroup("Menu group") }
        try {
            waitFor("entries")
            waitFor("group:Menu group")
            waitFor("group:none")

            hold("group:all")
            assertTrue("All only offers a new entry", compose.exists("groupMenu:new") && !compose.exists("groupMenu:choose") && !compose.exists("groupMenu:rename") && !compose.exists("groupMenu:delete"))
            compose.onNodeWithTag("groupMenu:new").performClick()
            waitFor("kind:Login")
            UiDevice.getInstance(instrumentation).pressBack()
            waitGone("kind:Login")

            hold("group:none")
            assertTrue("General only offers a new entry here", compose.exists("groupMenu:new") && !compose.exists("groupMenu:choose") && !compose.exists("groupMenu:rename") && !compose.exists("groupMenu:delete"))
            assertTrue(compose.onAllNodes(hasText("New entry here") and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            compose.onNodeWithTag("groupMenu:new").performClick()
            waitFor("kind:Login")
            UiDevice.getInstance(instrumentation).pressBack()
            waitGone("kind:Login")

            hold("group:Menu group")
            val order = listOf("groupMenu:new", "groupMenu:choose", "groupMenu:rename", "groupMenu:delete").map { tag ->
                assertTrue("$tag is in the menu", compose.exists(tag))
                compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot.top
            }
            assertEquals("the menu offers new, choose, rename and delete in that order", order.sorted(), order)
            assertTrue(compose.onAllNodes(hasText("Choose entries…") and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            assertTrue(compose.onAllNodes(hasText("Delete group") and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("saveGroupEntries")
            compose.onNodeWithTag("back").performClick()
            waitGone("saveGroupEntries")
            waitFor("groupPills")
        } finally {
            deleted(group)
        }
    }

    @Test
    fun chosenEntriesMoveIntoTheGroupAndMembersMoveOut() {
        val target = runBlocking { app.vault.createGroup("Target") }
        val source = runBlocking { app.vault.createGroup("Source") }
        login("Target one", "one@example.com", "target-Secret-1", source)
        login("Target two", "two@example.com", "target-Secret-2", source)
        login("Target three", "three@example.com", "target-Secret-3")
        login("Target four", "four@example.com", "target-Secret-4", target)
        login("Target five", "five@example.com", "target-Secret-5", target)
        try {
            waitFor("entries")
            waitFor("group:Target")
            hold("group:Target")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:Target one")
            waitForText("In Target")
            waitForText("Other entries")
            compose.onNodeWithTag("chooseEntry:Target four").assertIsOn()
            compose.onNodeWithTag("chooseEntry:Target one").assertIsOff()
            assertTrue("members do not repeat the group badge", !shownIn("Target", "chooseEntry:Target four"))
            assertTrue("other entries show the group they leave", shownIn("Source", "chooseEntry:Target one"))
            compose.onNodeWithTag("chooseEntry:Target one").assertHasClickAction()
            compose.onNodeWithTag("saveGroupEntries").assertIsNotEnabled()

            compose.onNodeWithTag("chooseEntry:Target one").performClick()
            compose.onNodeWithTag("chooseEntry:Target two").performClick()
            compose.onNodeWithTag("chooseEntry:Target three").performClick()
            compose.onNodeWithTag("chooseEntry:Target four").performClick()
            waitForText("Save · +3 −1")

            compose.onNodeWithTag("saveGroupEntries").performClick()
            compose.waitUntil(10_000) { app.filters.group.value == target }
            waitFor("entries")
            waitForText("Moved 3 entries to Target")
            compose.waitUntil(10_000) {
                val groups = app.vault.entries.value.associate { it.title to it.groupId }
                groups["Target one"] == target &&
                    groups["Target two"] == target &&
                    groups["Target three"] == target &&
                    groups["Target four"] == null &&
                    groups["Target five"] == target &&
                    app.vault.entries.value.filter { it.groupId == source }.isEmpty()
            }
        } finally {
            deleted(target, source)
        }
    }

    @Test
    fun undoInTheSnackbarRestoresEveryGroup() {
        val target = runBlocking { app.vault.createGroup("Undo target") }
        val source = runBlocking { app.vault.createGroup("Undo source") }
        login("Undo in", "in@example.com", "undo-Secret-1", source)
        login("Undo out", "out@example.com", "undo-Secret-2")
        login("Undo stay", "stay@example.com", "undo-Secret-3")
        login("Undo keep", "keep@example.com", "undo-Secret-4", target)
        try {
            waitFor("entries")
            waitFor("group:Undo target")
            hold("group:Undo target")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:Undo in")
            compose.onNodeWithTag("chooseEntry:Undo in").performClick()
            compose.onNodeWithTag("chooseEntry:Undo stay").performClick()
            compose.onNodeWithTag("chooseEntry:Undo keep").performClick()
            waitForText("Save · +2 −1")
            compose.onNodeWithTag("saveGroupEntries").performClick()
            compose.waitUntil(10_000) { app.filters.group.value == target }
            waitFor("entries")
            waitForText("Undo")
            compose.waitUntil(10_000) {
                val groups = app.vault.entries.value.associate { it.title to it.groupId }
                groups["Undo in"] == target && groups["Undo out"] == null && groups["Undo stay"] == target && groups["Undo keep"] == null
            }
            compose.onNode(hasText("Undo")).performClick()
            compose.waitUntil(15_000) {
                val groups = app.vault.entries.value.associate { it.title to it.groupId }
                groups["Undo in"] == source && groups["Undo out"] == null && groups["Undo stay"] == null && groups["Undo keep"] == target
            }
        } finally {
            deleted(target, source)
        }
    }

    @Test
    fun theChooseScreenSearchesByTitleAndByUsername() {
        val group = runBlocking { app.vault.createGroup("Search group") }
        login("Search member", "member@example.com", "search-Secret-1", group)
        login("Search mailbox", "unique@mail.example", "search-Secret-2")
        try {
            waitFor("entries")
            waitFor("group:Search group")
            hold("group:Search group")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:Search member")
            compose.onNodeWithTag("search").performTextInput("mailb")
            waitGone("chooseEntry:Search member")
            waitFor("chooseEntry:Search mailbox")
            compose.waitUntil(5_000) { !shown("In this group") }
            compose.onNodeWithTag("chooseEntry:Search mailbox").assertIsOff()
            compose.onNodeWithTag("chooseEntry:Search mailbox").performClick()
            compose.onNodeWithTag("chooseEntry:Search mailbox").assertIsOn()
            waitForText("Save · +1")
            compose.onNodeWithTag("search").performTextClearance()
            compose.onNodeWithTag("search").performTextInput("unique@mail")
            waitFor("chooseEntry:Search mailbox")
            waitGone("chooseEntry:Search member")
            compose.onNodeWithTag("chooseEntry:Search mailbox").assertIsOn()
            compose.onNodeWithTag("search").performTextClearance()
            waitFor("chooseEntry:Search member")
            compose.onNodeWithTag("chooseEntry:Search member").assertIsOn()
            compose.onNodeWithTag("search").performTextInput("zzz-nothing")
            waitForText("Nothing matches")
            compose.onNodeWithTag("search").performTextClearance()
            waitFor("chooseEntry:Search mailbox")
            compose.onNodeWithTag("chooseEntry:Search mailbox").assertIsOn()
        } finally {
            deleted(group)
        }
    }

    @Test
    fun leavingWithoutSavingChangesNothing() {
        val here = runBlocking { app.vault.createGroup("Leave here") }
        val elsewhere = runBlocking { app.vault.createGroup("Leave elsewhere") }
        login("Leave in", "in@example.com", "leave-Secret-1", here)
        login("Leave out", "out@example.com", "leave-Secret-2", elsewhere)
        try {
            waitFor("entries")
            waitFor("group:Leave here")
            hold("group:Leave here")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:Leave in")
            compose.onNodeWithTag("chooseEntry:Leave in").performClick()
            compose.onNodeWithTag("chooseEntry:Leave out").performClick()
            waitForText("Save · +1 −1")
            compose.onNodeWithTag("back").performClick()
            waitGone("saveGroupEntries")
            waitFor("groupPills")
            assertEquals(here, app.vault.entries.value.single { it.title == "Leave in" }.groupId)
            assertEquals(elsewhere, app.vault.entries.value.single { it.title == "Leave out" }.groupId)

            hold("group:Leave here")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:Leave in")
            compose.onNodeWithTag("chooseEntry:Leave in").performClick()
            waitForText("Save · −1")
            compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
            waitGone("saveGroupEntries")
            waitFor("groupPills")
            assertEquals(here, app.vault.entries.value.single { it.title == "Leave in" }.groupId)
        } finally {
            deleted(here, elsewhere)
        }
    }

    @Test
    fun anEmptyGroupOffersToChooseEntriesOrAddOne() {
        val group = runBlocking { app.vault.createGroup("Blank") }
        login("Somewhere else", "else@example.com", "blank-Secret-1")
        try {
            waitFor("entries")
            waitFor("group:Blank")
            compose.onNodeWithTag("group:Blank").performClick()
            waitFor("emptyGroup")
            waitForText("Nothing here yet")
            assertTrue("the old hint is gone", !shown("Tap + to add something here"))
            compose.onNodeWithTag("chooseEntries").performClick()
            waitFor("saveGroupEntries")
            waitForText("Choose entries")
            waitFor("chooseEntry:Somewhere else")
            compose.onNodeWithTag("back").performClick()
            waitFor("emptyGroup")
            compose.onNodeWithTag("emptyGroupAdd").performClick()
            waitFor("pick:Blank")
            compose.onNodeWithTag("pick:Blank").assertIsSelected()
            compose.onNodeWithTag("cancel").performClick()
            waitFor("emptyGroup")
        } finally {
            deleted(group)
        }
    }

    @Test
    fun aGroupIsRenamedFromTheMenuWithoutADeleteButton() {
        val group = runBlocking { app.vault.createGroup("Old name") }
        try {
            waitFor("entries")
            waitFor("group:Old name")
            hold("group:Old name")
            compose.onNodeWithTag("groupMenu:rename").performClick()
            waitFor("groupName")
            waitForText("Rename group")
            assertTrue("the rename dialog has no delete button", !compose.exists("deleteGroup"))
            compose.onNodeWithTag("groupName").performTextClearance()
            compose.onNodeWithTag("groupName").performTextInput("New name")
            compose.onNodeWithTag("saveGroup").performClick()
            waitFor("group:New name")
            compose.waitUntil(5_000) { app.vault.groups.value.any { it.id == group && it.name == "New name" } }
        } finally {
            deleted(group)
        }
    }

    @Test
    fun aGroupIsDeletedFromTheMenu() {
        val withEntries = runBlocking { app.vault.createGroup("Full group") }
        val empty = runBlocking { app.vault.createGroup("Empty group") }
        login("Left behind one", "one@example.com", "delete-Secret-1", withEntries)
        login("Left behind two", "two@example.com", "delete-Secret-2", withEntries)
        try {
            waitFor("entries")
            waitFor("group:Full group")
            hold("group:Full group")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            waitForText("Delete the group “Full group”?")
            waitForText("It has 2 entries.")
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitForText("2 entries moved to General")
            waitGone("group:Full group")
            compose.waitUntil(5_000) {
                app.vault.entries.value.any { it.title == "Left behind one" && it.groupId == null } &&
                    app.vault.entries.value.any { it.title == "Left behind two" && it.groupId == null }
            }

            waitFor("group:Empty group")
            hold("group:Empty group")
            compose.onNodeWithTag("groupMenu:delete").performClick()
            waitFor("confirmDeleteGroup")
            assertTrue("an empty group has no count or choices", !compose.exists("deleteGroupCount") && !compose.exists("deleteMoveTo") && !compose.exists("deleteToTrash"))
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitGone("group:Empty group")
        } finally {
            deleted(withEntries, empty)
        }
    }

    @Test
    fun longTitlesUsernamesAndGroupNamesStayInsideTheirRows() {
        val otherGroup = "Zeta long group name for badges"
        val openGroup = "Alpha"
        val second = runBlocking { app.vault.createGroup(otherGroup) }
        val first = runBlocking { app.vault.createGroup(openGroup) }
        val longTitle = "A very long entry title that should end with an ellipsis"
        val longUser = "a.very.long.username@example-long-domain.example"
        val otherTitle = "Other long entry title for the badge check"
        login(longTitle, longUser, "long-Secret-1", first)
        login(otherTitle, "other@example.com", "long-Secret-2", second)
        try {
            waitFor("entries")
            waitFor("group:$openGroup")
            hold("group:$openGroup")
            compose.onNodeWithTag("groupMenu:choose").performClick()
            waitFor("chooseEntry:$longTitle")
            compose.onNodeWithTag("chooseEntry:$longTitle").assertIsOn()
            compose.onNodeWithTag("chooseEntry:$otherTitle").assertIsOff()
            val row = compose.onNodeWithTag("chooseEntry:$otherTitle").fetchSemanticsNode().boundsInRoot
            val badge = compose.onNode(hasText(otherGroup) and hasAnyAncestor(hasTestTag("chooseEntry:$otherTitle")), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            val density = compose.activity.resources.displayMetrics.density
            assertTrue("the badge stays inside its row", badge.left >= row.left && badge.right <= row.right)
            assertTrue("the badge leaves room for the selection mark", badge.right <= row.right - 24f * density)
            compose.onNodeWithTag("chooseEntry:$otherTitle").performClick()
            compose.onNodeWithTag("chooseEntry:$otherTitle").assertIsOn()
            waitForText("Save · +1")
        } finally {
            deleted(first, second)
        }
    }

    @Test
    fun settingsStillRenamesAndDeletesGroups() {
        val group = runBlocking { app.vault.createGroup("In settings") }
        try {
            waitFor("entries")
            compose.onNodeWithTag("settings").performClick()
            waitFor("groups")
            compose.onNodeWithTag("groups").performClick()
            waitFor("groupRow:In settings")
            compose.onNodeWithTag("renameGroup:In settings").performClick()
            waitFor("groupName")
            assertTrue("the rename dialog in settings has no delete button", !compose.exists("deleteGroup"))
            compose.onNodeWithTag("groupName").performTextClearance()
            compose.onNodeWithTag("groupName").performTextInput("In settings two")
            compose.onNodeWithTag("saveGroup").performClick()
            waitFor("groupRow:In settings two")
            compose.onNodeWithTag("deleteGroup:In settings two").performClick()
            waitFor("confirmDeleteGroup")
            compose.onNodeWithTag("confirmDeleteGroup").performClick()
            waitGone("groupRow:In settings two")
        } finally {
            deleted(group)
        }
    }
}