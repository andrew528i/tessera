package dev.panzer.tessera

import android.os.Build
import android.content.res.Configuration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.swipeUp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.quick.QuickActivity
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.runBlocking
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class UiAuditShotsTest {
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val arguments = InstrumentationRegistry.getArguments()
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val language = app.resources.configuration.locales[0].language
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @org.junit.After
    fun leaveTheVaultUnpaired() {
        runBlocking {
            runCatching { app.reset(password) }
            runCatching { app.settings.setTheme(ThemeMode.SYSTEM) }
        }
    }
    private val shots = "/sdcard/Download/wave-5-k-shots/$language"
    private var currentFolder = "light"

    private fun waitForTheme(mode: ThemeMode) {
        val night = mode == ThemeMode.DARK
        val deadline = System.currentTimeMillis() + 15_000
        while ((compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES != night) {
            check(System.currentTimeMillis() < deadline) { "the $mode theme did not apply" }
            Thread.sleep(100)
        }
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            val shown = runCatching {
                compose.onAllNodes(androidx.compose.ui.test.isRoot(), useUnmergedTree = true).printToString(Int.MAX_VALUE)
            }.getOrElse { it.message ?: "no tree" }
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + shown, timeout)
        }
    }

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private val kindTag = androidx.compose.ui.test.SemanticsMatcher("kind tag") {
        it.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.TestTag)?.startsWith("kind:") == true
    }

    private fun waitKind() = compose.waitUntil(20_000) {
        compose.onAllNodes(kindTag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    }

    private fun waitGoneKind() = compose.waitUntil(15_000) {
        compose.onAllNodes(kindTag, useUnmergedTree = true).fetchSemanticsNodes().isEmpty()
    }

    private fun waitText(text: String, millis: Long = 20_000) =
        compose.waitUntil(millis) { compose.onAllNodes(hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }

    private fun click(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performClick()
    }

    private fun scrollTo(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo()
        compose.waitForIdle()
    }

    private fun clickScrolled(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        Thread.sleep(350)
        device.executeShellCommand("mkdir -p $shots/$currentFolder")
        device.executeShellCommand("screencap -p $shots/$currentFolder/$name.png")
    }

    private fun hold(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnLongClick)
    }

    private fun type(tag: String, value: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performTextClearance()
        compose.onNodeWithTag(tag).performTextInput(value)
    }

    private fun hideKeyboard() {
        val activity = compose.activity
        activity.runOnUiThread {
            activity.currentFocus?.clearFocus()
            val imm = activity.getSystemService(android.view.inputmethod.InputMethodManager::class.java)
            imm.hideSoftInputFromWindow(activity.window.decorView.windowToken, 0)
        }
        Thread.sleep(300)
    }

    @Test
    fun captureAllScreens() {
        for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
            runBlocking { app.settings.setTheme(mode) }
            waitForTheme(mode)
            currentFolder = folder
            compose.waitForIdle()
            Thread.sleep(500)
            captureFlow()
        }
    }

    private fun captureFlow() {
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) runCatching { app.reset(password) }
            app.settings.setSetupSeen(0)
        }
        waitFor("createVault")
        shot("01-welcome")
        click("joinVault")
        waitFor("scan")
        shot("02-join")
        device.pressBack()
        Thread.sleep(300)
        if (!compose.exists("createVault")) {
            device.pressBack()
            Thread.sleep(300)
        }
        waitFor("createVault")
        click("createVault")
        waitFor("newPassword")
        shot("03-create")
        type("newPassword", password)
        type("repeatPassword", password)
        click("create")
        waitFor("nextSteps")
        shot("04-next-steps")
        click("nextStep:Autofill")
        waitFor("setup")
        shot("05-setup")
        clickScrolled("setupDone")
        waitFor("nextStepsHide")
        click("nextStepsHide")
        compose.waitUntil(10_000) { !compose.exists("nextSteps") }
        waitFor("emptyVault")
        shot("06-vault-empty")

        var github = ""
        var wifi = ""
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.settings.decline(setOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS))
            val work = app.vault.createGroup("Work")
            val personal = app.vault.createGroup("Personal")
            github = app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "GitHub", false),
                    FieldValue("username", "alex.morgan", false),
                    FieldValue("password", "correct-horse-42", true),
                    FieldValue("urls", "https://github.com", false),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                ),
                work,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "GitLab", false),
                    FieldValue("username", "alex.morgan", false),
                    FieldValue("password", "password1", true),
                    FieldValue("urls", "https://gitlab.com", false),
                ),
                work,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Proton Mail", false),
                    FieldValue("username", "alex.morgan@proton.me", false),
                    FieldValue("password", "correct horse battery", true),
                    FieldValue("urls", "https://mail.proton.me", false),
                ),
                personal,
            )
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Hacker News", false),
                    FieldValue("username", "alex_morgan", false),
                    FieldValue("password", "password1", true),
                    FieldValue("urls", "https://news.ycombinator.com", false),
                ),
                personal,
            )
            app.vault.create(
                Kind.CARD,
                listOf(
                    FieldValue("title", "Visa Platinum", false),
                    FieldValue("card.holder", "Alex Morgan", false),
                    FieldValue("card.number", "4111111111111111", true),
                    FieldValue("card.expiry", "0829", false),
                    FieldValue("card.cvv", "123", true),
                    FieldValue("card.pin", "4321", true),
                ),
                personal,
            )
            wifi = app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Wi-Fi Café Lumen", false),
                    FieldValue("username", "Café Lumen", false),
                    FieldValue("password", "lumen-pass-2026", true),
                    FieldValue("urls", "androidapp://com.android.settings", false),
                ),
                personal,
            )
            app.vault.create(
                Kind.NOTE,
                listOf(
                    FieldValue("title", "Recovery codes", false),
                    FieldValue("notes", "24 six-word recovery words are printed and kept in the safe.\n\nOrder: blue river, copper lamp, quiet stone", false),
                ),
                personal,
            )
            app.vault.update(
                github,
                listOf(
                    FieldValue("title", "GitHub", false),
                    FieldValue("username", "alex.morgan", false),
                    FieldValue("password", "correct-horse-42", true),
                    FieldValue("urls", "https://github.com", false),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                    FieldValue("notes", "Work account", false),
                ),
                work,
            )
            app.vault.keepGenerated("qesZi4-vywjeq-gedgex", "github.com", null, "alex.morgan")
            val old = app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Old forum", false),
                    FieldValue("username", "alex_morgan", false),
                    FieldValue("password", "old-forum-pass", true),
                    FieldValue("urls", "https://www.phpbb.com", false),
                ),
                null,
            )
            app.vault.trash(old)
            Diagnostics.log("autofill", "saved: " + InstrumentationRegistry.getInstrumentation().targetContext.getString(R.string.autofill_saved, "GitHub"))
            Diagnostics.log("passkey", "signed in to github.com for https://github.com")
            Diagnostics.log("sync", "failed: nobody reachable: host is down")
            app.vault.exportFile(password)
        }
        waitFor("entry:GitHub")
        shot("07-vault")

        click("search")
        waitFor("tagFilter")
        shot("08-vault-search-tags")
        device.pressBack()
        waitFor("entries")

        click("add")
        waitKind()
        shot("09-add-kind-sheet")
        device.pressBack()
        waitGoneKind()

        click("entry:GitHub")
        waitFor("title")
        waitFor("totpCode")
        shot("10-entry-login")
        compose.onRoot().performTouchInput { swipeUp(startY = bottom * 0.8f, endY = bottom * 0.2f, durationMillis = 600) }
        compose.waitForIdle()
        shot("11-entry-login-bottom")
        click("back")
        waitFor("entries")

        click("entry:Wi-Fi Café Lumen")
        waitFor("shareNetwork")
        shot("12-entry-wifi")
        click("shareNetwork")
        waitFor("networkCode")
        shot("13-wifi-share")
        device.pressBack()
        waitGone("networkCode")
        click("back")
        waitFor("entries")

        click("entry:Visa Platinum")
        waitFor("cardFront")
        shot("14-entry-card")
        click("detailsView")
        Thread.sleep(700)
        shot("15-card-details")
        click("back")
        waitFor("entries")

        click("entry:GitHub")
        waitFor("edit")
        click("edit")
        waitFor("edit:title")
        shot("16-edit-login")
        click("addField")
        waitFor("fieldName")
        shot("17-new-field-dialog")
        device.pressBack()
        waitGone("fieldName")
        click("generate")
        waitFor("generated")
        shot("18-generate-sheet")
        device.pressBack()
        waitGone("generated")
        click("cancel")
        waitFor("title")
        click("back")
        waitFor("entries")

        click("entry:GitHub")
        waitFor("history")
        click("history")
        waitFor("versions")
        shot("19-history")
        click("version:0")
        waitFor("restoreVersion")
        shot("20-history-version")
        click("back")
        waitFor("versions")
        click("back")
        waitFor("title")
        click("back")
        waitFor("entries")

        hold("group:Work")
        waitFor("groupMenu:choose")
        shot("21-group-menu")
        click("groupMenu:choose")
        waitFor("chooseEntries")
        shot("22-choose-entries")
        click("back")
        waitFor("entries")

        click("settings")
        waitFor("syncNow")
        shot("23-settings-top")
        scrollTo("health")
        shot("24-settings-middle")
        scrollTo("resetPhone")
        compose.onRoot().performTouchInput { swipeUp(startY = bottom * 0.55f, endY = bottom * 0.35f) }
        Thread.sleep(300)
        shot("25-settings-bottom")

        clickScrolled("groups")
        waitFor("groupRow:Work")
        shot("26-groups")
        click("renameGroup:Work")
        waitFor("groupName")
        shot("27-group-rename")
        device.pressBack()
        waitGone("groupName")
        click("back")
        waitFor("groups")

        clickScrolled("trashList")
        waitFor("emptyTrash")
        shot("28-trash")
        click("purge:Old forum")
        waitFor("confirmPurge")
        shot("29-purge-dialog")
        device.pressBack()
        waitGone("confirmPurge")
        click("back")
        waitFor("devices")

        clickScrolled("devices")
        waitFor("device:${Build.MODEL}")
        shot("30-devices")
        click("addDevice")
        waitFor("showInvite")
        shot("31-add-device")
        click("showInvite")
        compose.waitUntil(20_000) { compose.exists("inviteCode") || compose.exists("inviteError") }
        shot("32-add-device-code")
        click("back")
        waitFor("showInvite")
        click("back")
        waitFor("device:${Build.MODEL}")
        click("back")
        waitFor("generator")

        clickScrolled("generator")
        waitFor("generatorSample")
        shot("33-generator")
        click("back")
        waitFor("generatedList")

        clickScrolled("generatedList")
        waitFor("back")
        Thread.sleep(800)
        shot("34-generated")
        click("back")
        waitFor("health")

        clickScrolled("health")
        compose.waitUntil(20_000) { compose.exists("healthFine") || compose.exists("weak:GitLab") || compose.exists("reused:GitLab") || compose.exists("weak:Hacker News") || compose.exists("reused:Hacker News") }
        Thread.sleep(500)
        shot("35-health")
        click("back")
        waitFor("permissions")

        clickScrolled("permissions")
        waitFor("permissionsSummary")
        shot("36-permissions")
        click("back")
        waitFor("importBackup")

        clickScrolled("importBackup")
        waitFor("sourceTessera")
        shot("37-import-sources")
        click("importBack")
        waitFor("journal")

        clickScrolled("journal")
        waitFor("journal")
        compose.waitUntil(20_000) { compose.exists("logEvent") || compose.exists("logRecord") || compose.exists("logEmpty") }
        Thread.sleep(500)
        shot("38-journal")
        click("logArea:technical")
        Thread.sleep(400)
        shot("39-journal-technical")
        click("back")
        waitFor("syncNow")
        device.pressBack()
        waitFor("entries")

        InstrumentationRegistry.getInstrumentation().targetContext.startActivity(QuickActivity.intent(app))
        Thread.sleep(1500)
        waitFor("quickSearch")
        device.pressBack()
        Thread.sleep(400)
        if (!compose.exists("quickSearch")) {
            InstrumentationRegistry.getInstrumentation().targetContext.startActivity(QuickActivity.intent(app))
            Thread.sleep(1200)
            waitFor("quickSearch")
            device.pressBack()
            Thread.sleep(400)
        }
        shot("40-quick-list")
        device.wait(Until.findObject(By.text("GitHub")), 10_000)?.click()
        Thread.sleep(800)
        shot("41-quick-details")
        for (i in 0 until 5) {
            if (compose.exists("entries")) break
            device.pressBack()
            Thread.sleep(400)
        }
        waitFor("entries")

        click("lock")
        waitFor("password")
        shot("42-unlock")
        type("password", password)
        click("unlock")
        waitFor("entries")
    }
}
