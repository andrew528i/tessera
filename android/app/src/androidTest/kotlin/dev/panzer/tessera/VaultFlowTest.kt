package dev.panzer.tessera

import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.graphics.Point
import android.os.Build
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.ui.MainActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import dev.panzer.tessera.data.Stage

@RunWith(AndroidJUnit4::class)
class VaultFlowTest {
    private val service = ServiceOff()

    private val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(compose)

    private val arguments = InstrumentationRegistry.getArguments()
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private var initial: Set<String>? = null
    private var generatedInitial: Set<String> = emptySet()

    @After
    fun cleanup() {
        val password = arguments.getString("password") ?: return
        val kept = initial ?: return
        runBlocking {
            if (app.vault.stage.value == Stage.Locked) {
                app.vault.unlock(password)
                app.vault.enter()
            }
            app.vault.reload()
            (app.vault.entries.value.map { it.id } + app.vault.trashed().map { it.id }).filter { it !in kept }.forEach { id -> runCatching { app.vault.purge(id) } }
            app.generated.load().filter { it.id !in generatedInitial }.forEach { item -> runCatching { app.vault.forgetGenerated(item.id) } }
            app.vault.lock()
        }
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

    private fun waitFor(tag: String, text: String, millis: Long = 30_000) {
        try {
            compose.waitUntil(millis) { compose.onAllNodes(hasTestTag(tag) and hasText(text), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" does not show \"$text\", the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    @Test
    fun pairUnlockBrowseAddTrashAndLock() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)

        runBlocking {
            app.settings.showSteps()
            app.settings.forgetDeclined(app.settings.values.first().declined)
        }
        compose.runOnUiThread { app.vault.lock() }
        compose.waitUntil(30_000) { compose.exists("joinVault") || compose.exists("link") || compose.exists("password") }
        if (compose.exists("joinVault")) {
            compose.onNodeWithTag("joinVault").performClick()
            waitFor("joinUseLink")
            compose.onNodeWithTag("joinUseLink").performClick()
            waitFor("link")
        }
        if (compose.exists("link")) {
            compose.onNodeWithTag("link").performTextInput(link!!)
            compose.onNodeWithTag("pair").performClick()
        }
        waitFor("password")

        compose.onNodeWithTag("password").performTextInput("not the password")
        compose.onNodeWithTag("password").performImeAction()
        waitFor("unlockError")
        compose.onNodeWithTag("password").performTextClearance()
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("unlock").performClick()
        waitFor("nextStep:Autofill")
        assertTrue("a phone that joined has another device and the passwords already", !compose.exists("nextStep:Device") && !compose.exists("nextStep:Import"))
        compose.onNodeWithTag("nextStep:Autofill").performClick()
        waitFor("setup")
        compose.onNodeWithTag("setupAutofill").assertIsDisplayed()
        if (InstrumentationRegistry.getInstrumentation().targetContext.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY_MESSAGING)) {
            compose.onNodeWithTag("setupSms").assertIsDisplayed()
        } else {
            compose.onNodeWithTag("setupSms").assertDoesNotExist()
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
            compose.onNodeWithTag("setupAutofillAction").performScrollTo().performClick()
            assertTrue("the system screen for passwords and passkeys opens", device.wait(Until.hasObject(By.pkg("com.android.settings")), 10_000))
            service.turnOn()
            device.pressBack()
            waitFor("setupAutofill")
            compose.waitUntil(10_000) { !compose.exists("setupAutofillAction") }
            compose.onNodeWithTag("setupDone").performScrollTo().performClick()
        } else {
            compose.onNodeWithTag("setupDone").performScrollTo().performClick()
            waitFor("nextStepsHide")
            compose.onNodeWithTag("nextStepsHide").performClick()
        }
        compose.waitUntil(10_000) { compose.exists("entries") && !compose.exists("nextSteps") }
        waitFor("entries")
        initial = runBlocking { app.vault.entries.value.map { it.id }.toSet() }
        generatedInitial = app.generated.load().map { it.id }.toSet()
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:GitHub"))
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:Proton"))
        compose.onNodeWithTag("entry:Proton").assertIsDisplayed()
        compose.onNodeWithTag("group:Work").assertIsDisplayed()

        compose.onNode(hasTestTag("tag:totp") and hasAnyAncestor(hasTestTag("entry:GitHub")), useUnmergedTree = true).assertIsDisplayed()
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        fun copied(): String? {
            var text: String? = null
            InstrumentationRegistry.getInstrumentation().runOnMainSync {
                text = compose.activity.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
            }
            return text
        }
        fun shown(text: String) = device.wait(Until.findObject(By.text(text)), 15_000) ?: error("no \"$text\" on screen")
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            compose.activity.getSystemService(ClipboardManager::class.java).clearPrimaryClip()
        }
        holdAndSlide(shown("GitHub").visibleCenter) {
            waitFor("copy:totp", millis = 15_000)
            waitFor("remaining", millis = 15_000)
            shown("One-time code").visibleCenter
        }
        compose.waitUntil(15_000) { copied()?.matches(Regex("""\d{6}""")) == true }
        compose.waitUntil(15_000) { !compose.exists("holdMenu") }
        val before = copied()
        holdAndTouchElsewhere(
            shown("GitHub").visibleCenter,
            Point(40, device.displayHeight - 160),
            whileHeld = { waitFor("holdMenu", millis = 15_000) },
            afterTouch = { compose.waitUntil(15_000) { !compose.exists("holdMenu") } },
        )
        assertEquals("a second finger closes the menu and copies nothing", before, copied())
        compose.onNodeWithTag("entry:GitHub").performSemanticsAction(SemanticsActions.OnLongClick)
        waitFor("copy:username", millis = 15_000)
        compose.onNodeWithTag("copy:username").performClick()
        compose.waitUntil(15_000) { copied() == "octocat" }
        assertTrue("copying from the list keeps the list", compose.exists("entries"))
        compose.onNode(hasTestTag("tag:note") and hasAnyAncestor(hasTestTag("entry:Wi-Fi")), useUnmergedTree = true).assertExists()
        assertTrue("the tag filter stays hidden until the search is used", !compose.exists("tagFilter"))
        compose.onNodeWithTag("search").performClick()
        waitFor("tagFilter")
        compose.onNodeWithTag("tagFilter:note").performClick()
        compose.waitUntil(15_000) { !compose.exists("entry:GitHub") && !compose.exists("entry:Proton") }
        waitFor("entry:Wi-Fi")
        compose.onNodeWithTag("tagFilter:note").performClick()
        waitFor("entry:GitHub")

        compose.onNodeWithTag("search").performTextInput("git")
        compose.waitUntil(15_000) { !compose.exists("entry:Proton") }
        compose.onNodeWithTag("entry:GitHub").performClick()
        waitFor("totpCode")
        val code = compose.onNodeWithTag("totpCode", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }
        assertTrue("code looks like 123 456: $code", Regex("""\d{3} \d{3}""").matches(code))
        compose.onNodeWithTag("back").performClick()
        compose.onNodeWithTag("search").performTextClearance()

        val network = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Office Wi-Fi", false),
                    FieldValue("username", "Office;Net", false),
                    FieldValue("password", "wifi:pass,1", true),
                    FieldValue("urls", "androidapp://com.android.settings", false),
                ),
                null,
            )
        }
        compose.onNodeWithTag("search").performTextInput("Office")
        waitFor("entry:Office Wi-Fi")
        compose.onNodeWithTag("entry:Office Wi-Fi").performClick()
        waitFor("shareNetwork")
        compose.onNodeWithTag("shareNetwork").performClick()
        waitFor("networkCode")
        compose.onNodeWithTag("networkName").assertTextEquals("Office;Net")
        device.pressBack()
        waitGone("networkCode")
        compose.onNodeWithTag("back").performClick()
        compose.onNodeWithTag("search").performTextClearance()
        runBlocking { app.vault.purge(network) }

        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("trash").assertDoesNotExist()
        compose.onNodeWithTag("edit:title").performTextInput("Device test")
        compose.onNodeWithTag("edit:username").performTextInput("robot@example.com")
        compose.onNodeWithTag("generate").performClick()
        waitFor("usePassword")
        compose.waitUntil(15_000) { compose.onNodeWithTag("generated").fetchSemanticsNode().config[SemanticsProperties.Text].any { it.text.isNotEmpty() } }
        compose.onNodeWithTag("usePassword").performClick()
        waitGone("usePassword")
        compose.onNodeWithTag("edit:urls:0").performScrollTo().performTextInput("example.com")
        compose.onNodeWithTag("addWebsite").performScrollTo().performClick()
        waitFor("edit:urls:1")
        compose.onNodeWithTag("edit:urls:1").performTextInput("http://login.example.com")
        compose.onNodeWithTag("addWebsite").performScrollTo().performClick()
        waitFor("edit:urls:2")
        compose.onNodeWithTag("edit:urls:2").performTextInput("EXAMPLE.com")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        compose.onNodeWithTag("field:password").assertIsDisplayed()
        val saved = app.vault.entries.value.first { it.title == "Device test" }
        assertTrue("websites: ${saved.urls}", saved.urls == listOf("https://example.com", "http://login.example.com"))
        compose.onNodeWithTag("shareNetwork").assertDoesNotExist()

        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:username")
        compose.onNodeWithTag("edit:username").performTextClearance()
        compose.onNodeWithTag("edit:username").performTextInput("robot2@example.com")
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(15_000) { app.vault.entries.value.any { it.title == "Device test" && it.username == "robot2@example.com" } }
        waitFor("history")
        compose.onNodeWithTag("history").performScrollTo().performClick()
        waitFor("version:0")
        compose.onNodeWithTag("versionField:username").assertDoesNotExist()
        compose.onNodeWithTag("version:0").performClick()
        waitFor("versionField:username")
        compose.onNodeWithTag("restoreVersion").performScrollTo().performClick()
        waitFor("confirmRestore")
        compose.onNodeWithTag("confirmRestore").performClick()
        compose.waitUntil(15_000) { app.vault.entries.value.any { it.title == "Device test" && it.username == "robot@example.com" } }
        waitFor("title")
        waitGone("versions")

        compose.onNodeWithTag("trash").assertDoesNotExist()
        compose.onNodeWithTag("edit").performClick()
        waitFor("trash")
        compose.onNodeWithTag("trash").performScrollTo().performClick()
        waitFor("confirmTrash")
        compose.onNodeWithTag("confirmTrash").performClick()
        waitFor("entries")
        waitGone("entry:Device test")
        compose.waitUntil(10_000) { compose.onAllNodes(hasText("Undo")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasText("Undo")).performClick()
        compose.waitUntil(15_000) { app.vault.entries.value.any { it.title == "Device test" } }
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:Device test"))
        compose.onNodeWithTag("entry:Device test").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("trash")
        compose.onNodeWithTag("trash").performScrollTo().performClick()
        waitFor("confirmTrash")
        compose.onNodeWithTag("confirmTrash").performClick()
        waitGone("entry:Device test")
        waitFor("entries")
        compose.waitUntil(15_000) { compose.onAllNodes(hasText("Undo")).fetchSemanticsNodes().isNotEmpty() }
        compose.waitUntil(30_000) { compose.onAllNodes(hasText("Undo")).fetchSemanticsNodes().isEmpty() }

        compose.onNodeWithTag("settings").performClick()
        waitFor("trashList")
        compose.onNodeWithTag("trashList").performScrollTo().performClick()
        waitFor("restore:Device test")
        compose.onNodeWithTag("restore:Device test").performClick()
        waitFor("trashEmpty")
        compose.onNodeWithTag("back").performClick()
        waitFor("trashList")

        val hub = runBlocking { app.vault.devices() }.first { it.desktop }
        val hubPort = Regex("port=([0-9]+)").find(link!!)?.groupValues?.get(1) ?: error("the pairing link has no port")
        compose.onNodeWithTag("devices").performScrollTo().performClick()
        waitFor("device:${hub.name}")
        waitFor("deviceStatus:${hub.name}", "Online now")
        compose.onNodeWithTag("devicePlace:${hub.name}", useUnmergedTree = true).assertTextEquals("10.0.2.2:$hubPort")
        compose.onNodeWithTag("back").performClick()
        waitGone("device:${hub.name}")
        waitFor("trashList")

        val keptId = runBlocking { app.vault.keepGenerated("Kept-for-later-42", "kept.vaultflow.test", null, null) }
        val kept = app.generated.find(keptId) ?: error("the generated password is not in the history")
        val keptTitle = Matcher.title(Target(kept.domain, kept.packageName))
        compose.onNodeWithTag("generatedList").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("saveGenerated:$keptTitle")
        compose.onNodeWithTag("saveGenerated:$keptTitle").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("save").performClick()
        waitFor("title")
        val fromGenerated = app.vault.entries.value.first { it.title == keptTitle }
        assertTrue("websites: ${fromGenerated.urls}", fromGenerated.urls == listOf("https://kept.vaultflow.test"))
        assertTrue("password", runBlocking { app.vault.item(fromGenerated.id) }.fields.any { it.name == "password" && it.value == "Kept-for-later-42" })
        compose.onNodeWithTag("back").performClick()
        waitGone("generated:$keptTitle")
        assertTrue("the saved password left the history", app.generated.items.value.none { it.id == kept.id })
        compose.onNodeWithTag("back").performClick()
        waitFor("trashList")
        compose.onNodeWithTag("back").performScrollTo().performClick()
        waitFor("entries")
        compose.onNodeWithTag("entries").performScrollToNode(hasTestTag("entry:Device test"))

        compose.onNodeWithTag("settings").performClick()
        waitFor("trashList")
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("entries")
        waitGone("trashList")

        compose.onNodeWithTag("settings").performClick()
        waitFor("trashList")
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("trashList")
        assertEquals("the vault stays open inside the auto-lock time", Stage.Unlocked, app.vault.stage.value)
        compose.onNodeWithTag("back").performScrollTo().performClick()
        waitFor("entries")

        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entry:GitHub")
        assertTrue("finished steps do not come back", !compose.exists("nextSteps"))
        compose.onNodeWithTag("lock").performClick()
        waitFor("password")
    }

}
