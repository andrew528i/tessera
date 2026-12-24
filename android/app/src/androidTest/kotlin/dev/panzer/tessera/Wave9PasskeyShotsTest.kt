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
class Wave9PasskeyShotsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val language = app.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/wave-9-passkey-shots/android/$language"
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
    fun capturePasskeyDetailsWithTheirDayTheSecondStepAndANamedSecondKeyInBothThemes() {
        fun key(slot: String?, id: String, discoverable: Boolean, label: String?) = listOfNotNull(
            FieldValue(name(slot, "rp"), "vault.bitwarden.com", false),
            FieldValue(name(slot, "id"), id, false),
            FieldValue(name(slot, "user"), "dXNlcg", false),
            FieldValue(name(slot, "name"), "jane@example.com", false),
            FieldValue(name(slot, "key"), "AQID", true),
            if (discoverable) null else FieldValue(name(slot, "discoverable"), "false", false),
            label?.let { FieldValue(name(slot, "label"), it, false) },
        )
        fun login(title: String, keys: List<FieldValue>) = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", title, false), FieldValue("username", "jane@example.com", false), FieldValue("urls", "https://vault.bitwarden.com", false)) + keys,
                null,
            )
        }
        device.executeShellCommand("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        login("Example shop", key(null, "AAEC", true, null) + key("AAEC", "AAEC", true, null))
        login("Bitwarden", key(null, "AAED", false, null) + key("AAED", "AAED", false, null) + key("AAEE", "AAEE", true, "Laptop"))
        login(
            "Five keys",
            key(null, "AAF1", true, null) + key("AAF1", "AAF1", true, null) + key("AAF2", "AAF2", true, "Phone") + key("AAF3", "AAF3", false, null) +
                key("AAF4", "AAF4", true, "Work laptop") + key("AAF5", "AAF5", true, null),
        )
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            open("Example shop")
            compose.onNodeWithTag("passkeyToggle").performScrollTo().performClick()
            waitFor("passkeyAdded")
            capture(folder, "one-key")
            device.pressBack()
            open("Bitwarden")
            compose.onNodeWithTag("passkeyToggle:1").performScrollTo().performClick()
            waitFor("passkeyAdded:1")
            compose.onNodeWithTag("removePasskey:1").performScrollTo()
            capture(folder, "two-keys")
            device.pressBack()
            open("Five keys")
            compose.onNodeWithTag("passkeyToggle:4").performScrollTo()
            capture(folder, "five-keys")
            compose.onNodeWithTag("passkeyToggle:3").performClick()
            compose.onNodeWithTag("namePasskey:3").performScrollTo().performClick()
            waitFor("passkeyName")
            capture(folder, "name-dialog")
            device.pressBack()
            compose.waitForIdle()
            if (compose.exists("passkeyName")) device.pressBack()
            compose.onNodeWithTag("removePasskey:3").performScrollTo().performClick()
            waitFor("confirmRemovePasskey")
            capture(folder, "remove-dialog")
            device.pressBack()
            compose.waitForIdle()
            device.pressBack()
        }
    }

    private fun name(slot: String?, part: String) = if (slot == null) "passkey.$part" else "passkey.$slot.$part"
}
