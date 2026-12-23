package dev.panzer.tessera

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.ui.screens.DeviceRow
import dev.panzer.tessera.ui.screens.hiddenWaiting
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TesseraTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.HiddenInfo
import uniffi.tessera.PeerInfo

@RunWith(AndroidJUnit4::class)
class DeviceMarksTest {
    @get:Rule
    val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val day = 24 * 60 * 60 * 1000L

    private fun peer(name: String, release: String?, lastSeen: Long?, behind: Boolean = false, outdated: Boolean = false, silent: Boolean = false, self: Boolean = false) =
        PeerInfo("fp-$name", name, false, emptyList(), self, lastSeen?.toULong(), release, 2u, lastSeen?.toULong(), behind, outdated, silent)

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun exists(tag: String) = compose.onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun devicesShowTheirVersionAndOnlyStaleOnesOfferRemoval() {
        val now = System.currentTimeMillis()
        val removed = mutableListOf<String>()
        val rows = listOf(
            peer("Pixel 9", "1.3.0", now, self = true),
            peer("Work laptop", "1.3.0", now - 2 * 60 * 60 * 1000L),
            peer("Old tablet", null, now - 45 * day, behind = true, outdated = true, silent = true),
            peer("Spare phone", "1.2.1", now - 3 * day, outdated = true),
            peer("Lost phone", null, null, silent = true),
        )
        compose.setContent {
            TesseraTheme {
                Column(Modifier.fillMaxSize().background(Palette.background).statusBarsPadding()) {
                    rows.forEach { row -> DeviceRow(row, null, canRemove = true, onClick = {}, onRemove = { removed += row.name }) }
                }
            }
        }
        assertEquals(context.getString(R.string.devices_version, "1.3.0"), text("deviceVersion:Work laptop"))
        assertTrue("an unknown version is not printed twice", !exists("deviceVersion:Old tablet"))
        assertTrue(!exists("deviceWarning:Pixel 9") && !exists("deviceWarning:Work laptop"))
        assertTrue("only silent devices offer Remove", listOf("Pixel 9", "Work laptop", "Spare phone").none { exists("removeStale:$it") })
        val days = context.resources.getQuantityString(R.plurals.devices_silent_days, 45, 45)
        assertEquals(context.getString(R.string.devices_needs_update) + " · " + days, text("deviceWarning:Old tablet"))
        assertEquals(context.getString(R.string.devices_needs_update), text("deviceWarning:Spare phone"))
        assertEquals(context.getString(R.string.devices_silent_long), text("deviceWarning:Lost phone"))
        compose.waitForIdle()
        device.executeShellCommand("mkdir -p /sdcard/Download/wave-7-w3")
        device.executeShellCommand("screencap -p /sdcard/Download/wave-7-w3/device-marks.png")
        compose.onNodeWithTag("removeStale:Old tablet").performClick()
        assertEquals(listOf("Old tablet"), removed)
    }

    @Test
    fun noRemoveIsOfferedWhereItCannotWork() {
        val stale = peer("Old tablet", null, null, silent = true)
        compose.setContent { TesseraTheme { DeviceRow(stale, null, canRemove = false, onClick = {}, onRemove = {}) } }
        assertEquals(context.getString(R.string.devices_silent_long), text("deviceWarning:Old tablet"))
        assertTrue(!exists("removeStale:Old tablet"))
    }

    @Test
    fun aHiddenSpaceNamesTheDevicesItWaitsFor() {
        compose.setContent {
            TesseraTheme {
                Column {
                    Text(hiddenWaiting(HiddenInfo(true, listOf("Old tablet", "Spare phone"), false, 3u, 0u)), Modifier.testTag("named"))
                    Text(hiddenWaiting(HiddenInfo(true, emptyList(), false, 3u, 0u)), Modifier.testTag("unnamed"))
                }
            }
        }
        val named = context.getString(R.string.hidden_warning_waiting_named, "Old tablet, Spare phone")
        assertEquals(named, text("named"))
        assertEquals(context.getString(R.string.hidden_warning_waiting), text("unnamed"))
    }
}
