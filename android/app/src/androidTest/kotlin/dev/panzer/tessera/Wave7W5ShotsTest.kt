package dev.panzer.tessera

import android.content.res.Configuration
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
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
class Wave7W5ShotsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = arguments.getString("link")
    private val password = arguments.getString("password")
    private val language = app.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/wave-7-w5-shots/android/$language"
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
    fun captureBillingAddressAndChecklistInBothThemes() {
        runBlocking {
            app.vault.create(
                Kind.CARD,
                listOf(
                    FieldValue("title", "Travel Visa", false),
                    FieldValue("card.holder", "Anna Schmidt", false),
                    FieldValue("card.number", "4111 1111 1111 1111", true),
                    FieldValue("card.expiry", "08/29", false),
                    FieldValue("card.cvv", "123", true),
                    FieldValue("card.billing.email", "anna.schmidt@example.com", false),
                    FieldValue("card.billing.phone", "+49 30 1234567", false),
                    FieldValue("card.billing.line1", "Unter den Linden 1", false),
                    FieldValue("card.billing.city", "Berlin", false),
                    FieldValue("card.billing.postal", "10117", false),
                    FieldValue("card.billing.country", "Germany", false),
                ),
                null,
            )
            app.vault.create(Kind.NOTE, listOf(FieldValue("title", "Packing list", false), FieldValue("notes", "# Rome, May\n\n- [x] Passport\n- [ ] Tickets\n- [ ] Travel insurance\n- [ ] Adapter plug", false)), null)
        }
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            setTheme(mode)
            open("Travel Visa")
            waitFor("billing")
            compose.onNodeWithTag("billing").performScrollTo()
            capture(folder, "card-billing-details")
            compose.onNodeWithTag("edit").performScrollTo().performClick()
            waitFor("billingToggle")
            compose.onNodeWithTag("edit:card.billing.country").performScrollTo()
            capture(folder, "card-billing-editor")
            compose.onNodeWithTag("cancel").performScrollTo().performClick()
            waitFor("title")
            device.pressBack()
            compose.onNodeWithTag("add").performClick()
            val cardKind = "kind:" + app.getString(R.string.kind_card)
            waitFor(cardKind)
            compose.onNodeWithTag(cardKind).performClick()
            waitFor("billingToggle")
            compose.onNodeWithTag("billingToggle").performScrollTo()
            capture(folder, "card-billing-new-folded")
            compose.onNodeWithTag("billingToggle").performClick()
            waitFor("edit:card.billing.name")
            compose.onNodeWithTag("edit:card.billing.name").performScrollTo()
            capture(folder, "card-billing-new-open")
            compose.onNodeWithTag("cancel").performClick()
            open("Packing list")
            waitFor("md:unchecked")
            compose.onAllNodes(hasTestTag("md:unchecked"), useUnmergedTree = true)[0].performClick()
            compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("md:checked"), useUnmergedTree = true).fetchSemanticsNodes().size == 2 }
            capture(folder, "note-checklist-ticked")
            compose.onNodeWithText(app.getString(R.string.main_undo)).performClick()
            compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("md:checked"), useUnmergedTree = true).fetchSemanticsNodes().size == 1 }
            device.pressBack()
        }
    }
}
