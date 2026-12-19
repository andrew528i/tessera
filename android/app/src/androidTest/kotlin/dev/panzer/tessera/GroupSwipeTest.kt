package dev.panzer.tessera

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.down
import androidx.compose.ui.test.moveTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.up
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.swipe
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.components.UNGROUPED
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
class GroupSwipeTest {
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

    private val created = mutableListOf<String>()

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun group(name: String): String = runBlocking {
        app.vault.groups.value.filter { it.name == name }.forEach { runCatching { app.vault.deleteGroup(it.id) } }
        app.vault.createGroup(name).also { created += it }
    }

    private fun deleteGroups() {
        runBlocking { created.forEach { runCatching { app.vault.deleteGroup(it) } } }
        created.clear()
        instrumentation.runOnMainSync { app.filters.group.value = ALL_GROUPS }
    }

    @After
    fun cleanup() = deleteGroups()

    private fun currentGroup() = app.filters.group.value

    private fun waitGroup(key: String) {
        try {
            compose.waitUntil(5_000) { currentGroup() == key }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("group stayed ${currentGroup()} instead of $key", timeout)
        }
        compose.waitForIdle()
    }

    private fun flickLeft() {
        compose.onNodeWithTag("entries").performTouchInput { swipe(Offset(width - 60f, height / 2f), Offset(width - 190f, height / 2f), durationMillis = 200) }
        compose.waitForIdle()
    }

    private fun flickRight() {
        compose.onNodeWithTag("entries").performTouchInput { swipe(Offset(60f, height / 2f), Offset(190f, height / 2f), durationMillis = 200) }
        compose.waitForIdle()
    }

    private fun drag(from: Float, to: Float, millis: Long, dy: Float = 0f) {
        compose.onNodeWithTag("entries").performTouchInput {
            val y = height / 2f
            val start = Offset(width * from, y)
            val end = Offset(width * to, y + height * dy)
            val steps = 12
            val step = (millis / steps).coerceAtLeast(1)
            down(start)
            repeat(steps) { i ->
                val f = (i + 1).toFloat() / steps
                moveTo(Offset(start.x + (end.x - start.x) * f, start.y + (end.y - start.y) * f), step)
            }
            advanceEventTime(250)
            up()
        }
        compose.waitForIdle()
    }

    private fun assertSettled() {
        val root = compose.onRoot().fetchSemanticsNode().boundsInRoot
        compose.waitUntil(5_000) {
            val bounds = compose.onNodeWithTag("entries").fetchSemanticsNode().boundsInRoot
            kotlin.math.abs(bounds.left - root.left) <= 1f && kotlin.math.abs(bounds.width - root.width) <= 1f
        }
    }

    @Test
    fun aQuickFlickSwitchesTheGroup() {
        val groups = (1..8).map { group("Swipe $it") }
        try {
            waitFor("entries")
            waitFor("group:none")
            flickLeft()
            waitGroup(UNGROUPED)
            flickLeft()
            waitGroup(groups[0])
            assertSettled()
        } finally {
            deleteGroups()
        }
    }

    @Test
    fun aSlowDragSwitchesPastHalfAndComesBackBelowIt() {
        val groups = (1..3).map { group("Swipe $it") }
        try {
            waitFor("entries")
            waitFor("group:none")
            drag(0.95f, 0.95f - 0.25f, 700)
            waitGroup(ALL_GROUPS)
            assertSettled()
            drag(0.95f, 0.95f - 0.6f, 700)
            waitGroup(UNGROUPED)
            assertSettled()
        } finally {
            deleteGroups()
        }
    }

    @Test
    fun verticalAndDiagonalDragsNeverLeaveTheGroupHalfway() {
        val groups = (1..4).map { group("Swipe $it") }
        try {
            waitFor("entries")
            waitFor("group:none")
            (1..12).forEach { n ->
                runBlocking {
                    app.vault.create(
                        Kind.LOGIN,
                        listOf(FieldValue("title", "Swipe login $n", false), FieldValue("password", "swipe-secret-$n", true)),
                        null,
                    )
                }
            }
            waitFor("entry:Swipe login 1")
            val before = currentGroup()
            compose.onNodeWithTag("entries").performTouchInput {
                swipe(Offset(width / 2f, height * 0.85f), Offset(width / 2f, height * 0.25f), durationMillis = 500)
            }
            compose.waitForIdle()
            waitGroup(before)
            assertSettled()
            drag(0.95f, 0.65f, 250, dy = -0.2f)
            assertSettled()
            val after = currentGroup()
            assertTrue("the diagonal drag lands on a page, not between: $after", after == before || after == UNGROUPED)
            waitGroup(after)
            flickLeft()
            waitGroup(if (after == ALL_GROUPS) UNGROUPED else groups[0])
            assertSettled()
        } finally {
            deleteGroups()
        }
    }

    @Test
    fun manyGroupsAndBothEndsKeepTheirEdges() {
        val groups = (1..10).map { group("Swipe $it") }
        try {
            waitFor("entries")
            waitFor("group:none")
            val keys = listOf(ALL_GROUPS, UNGROUPED) + app.vault.groups.value.map { it.id }
            assertTrue("the many groups are all in the pager: ${keys.size}", keys.size >= 12)
            keys.drop(1).forEach { key ->
                flickLeft()
                waitGroup(key)
            }
            assertSettled()
            flickLeft()
            waitGroup(keys.last())
            assertSettled()
            keys.dropLast(1).reversed().forEach { key ->
                flickRight()
                waitGroup(key)
            }
            waitGroup(ALL_GROUPS)
            assertSettled()
            flickRight()
            waitGroup(ALL_GROUPS)
            assertSettled()
        } finally {
            deleteGroups()
        }
    }
}
