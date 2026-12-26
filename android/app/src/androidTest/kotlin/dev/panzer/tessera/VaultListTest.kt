package dev.panzer.tessera

import android.content.ClipboardManager
import android.content.res.Configuration
import android.util.Base64
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeUp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.NoPeers
import java.io.File
import java.security.MessageDigest
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.generator
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.ImportFormat
import uniffi.tessera.Kind
import uniffi.tessera.Placement
import uniffi.tessera.Style

@RunWith(AndroidJUnit4::class)
class VaultListTest {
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

    private fun waitGone(tag: String, millis: Long = 15_000) = compose.waitUntil(millis) { !compose.exists(tag) }

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("") { it.text }

    private fun typed(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.EditableText].text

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

    @Test
    fun anEntryWithOnlyAnAppLinkShowsTheAppIcon() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Settings app", false),
                    FieldValue("username", "me", false),
                    FieldValue("password", "app-pass-1", true),
                    FieldValue("urls", "androidapp://com.android.settings", false),
                ),
                null,
            )
        }
        waitFor("entry:Settings app")
        try {
            compose.waitUntil(15_000) {
                compose.onAllNodes(hasTestTag("tileIcon") and hasAnyAncestor(hasTestTag("entry:Settings app")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the entry with only an app link shows no icon\n" + compose.onRoot().printToString(), timeout)
        }
    }

    @Test
    fun theGeneratorUsesTheStyleChosenInSettings() {
        val saved = runBlocking { app.settings.values.first() }
        try {
            waitFor("entries")
            compose.onNodeWithTag("settings").performClick()
            waitFor("generator")
            compose.onNodeWithTag("generator").performScrollTo().performClick()
            waitFor("generatorStyle:WORDS")
            compose.onNodeWithTag("generatorStyle:WORDS").performClick()
            waitFor("generatorLength")
            compose.onNodeWithTag("generatorLength").performSemanticsAction(SemanticsActions.SetProgress) { it(6f) }
            compose.waitUntil(5_000) { runBlocking { app.settings.values.first().generator() } == (Style.WORDS to 6) }
            val words = Regex("""([a-z]+-){6}[A-Za-z0-9]{5}""")
            compose.waitUntil(5_000) { words.matches(text("generatorSample")) }
            compose.onNodeWithTag("back").performClick()
            waitFor("generator")
            compose.onNodeWithTag("back").performScrollTo().performClick()

            waitFor("add")
            compose.onNodeWithTag("add").performClick()
            waitFor("kind:Login")
            compose.onNodeWithTag("kind:Login").performClick()
            waitFor("generate")
            compose.onNodeWithTag("generate").performClick()
            waitFor("usePassword")
            compose.waitUntil(5_000) { words.matches(text("generated")) }
            assertTrue("the sheet has no style chips", !compose.exists("style:Symbols") && !compose.exists("style:Strong"))
            val first = text("generated")
            compose.onNodeWithTag("regenerate").performClick()
            compose.waitUntil(5_000) { text("generated") != first && words.matches(text("generated")) }
            compose.onNodeWithTag("usePassword").performClick()
            waitGone("usePassword")
        } finally {
            runBlocking {
                val (style, length) = saved.generator()
                app.settings.setGenerator(style, length)
            }
        }
    }

    @Test
    fun thePasswordCheckListsReusedAndWeakPasswordsWithoutShowingThem() {
        login("Health one", "one@example.com", "password1")
        login("Health two", "two@example.com", "password1")
        waitFor("entries")
        compose.onNodeWithTag("settings").performClick()
        waitFor("health")
        compose.onNodeWithTag("health").performScrollTo().performClick()
        waitFor("reused:Health one")
        waitFor("reused:Health two")
        waitFor("weak:Health one")
        assertTrue("passwords are never shown", compose.onAllNodes(hasText("password1", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
        compose.onNodeWithTag("weak:Health two").performScrollTo().performClick()
        waitFor("title")
        assertEquals("Health two", text("title"))
    }

    @Test
    fun thousandsOfWeakAndTrashedEntriesOpenAtOnceAndLeaveAtOnce() {
        val csv = "name,url,username,password,note\n" + (0 until 3000).joinToString("") { "Many $it,https://many$it.example,user$it,many$it,\n" }
        val imported = runBlocking { app.vault.importFile(ImportFormat.CHROME_CSV, csv.toByteArray(), null, null, Placement.GENERAL, null) }
        waitFor("entries")
        compose.onNodeWithTag("settings").performClick()
        waitFor("health")
        compose.onNodeWithTag("health").performScrollTo().performClick()
        waitFor("healthList")
        compose.waitUntil(20_000) { compose.onAllNodes(hasText("user", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("back").performClick()
        assertEquals(3000u, runBlocking { app.vault.undoImport(imported.activity) })
        waitFor("trashList")
        compose.onNodeWithTag("trashList").performScrollTo().performClick()
        waitFor("emptyTrash")
        compose.onNodeWithTag("emptyTrash").performClick()
        waitFor("confirmEmptyTrash")
        compose.onNodeWithTag("confirmEmptyTrash").performClick()
        waitFor("trashEmpty")
        assertTrue(runBlocking { app.vault.trashed() }.isEmpty())
    }

    @Test
    fun missingPermissionsAreAskedForOnceAndAgainOnlyAfterBeingTakenBack() {
        val device = UiDevice.getInstance(instrumentation)
        val prompts = listOf(Prompts.SERVICE, Prompts.NETWORK, Prompts.SMS, Prompts.NOTIFICATIONS)
        listOf("RECEIVE_SMS", "POST_NOTIFICATIONS", "ACCESS_LOCAL_NETWORK").forEach { device.executeShellCommand("pm grant ${app.packageName} android.permission.$it") }
        try {
            runBlocking { app.settings.forgetDeclined(prompts) }
            waitFor("reminder")
            compose.onNodeWithTag("reminderLater").performClick()
            waitGone("reminder")
            assertTrue("a polite no is remembered", Prompts.SERVICE in runBlocking { app.settings.values.first().declined })

            runBlocking { app.settings.forgetDeclined(prompts) }
            waitFor("reminder")
            compose.onNodeWithTag("reminderTurnOn").performClick()
            assertTrue("the system screen opens", device.wait(Until.hasObject(By.pkg("com.android.settings")), 10_000))
            service.turnOn()
            runBlocking { app.settings.decline(listOf(Prompts.SERVICE)) }
            device.pressBack()
            waitGone("reminder")
            compose.waitUntil(5_000) { Prompts.SERVICE !in runBlocking { app.settings.values.first().declined } }

            compose.onNodeWithTag("settings").performClick()
            waitFor("permissions")
            compose.onNodeWithTag("permissions").performScrollTo().performClick()
            waitFor("autofill")
            waitFor("permission:camera")
        } finally {
            runBlocking { app.settings.forgetDeclined(prompts) }
        }
    }

    @Test
    fun theJournalShowsWhatHappenedNewestFirst() {
        val mark = "log check ${System.nanoTime()}"
        Diagnostics.log("passkey", "$mark asked for a passkey, offered 1")
        compose.waitUntil(5_000) { Diagnostics.records().any { mark in it.message } }

        compose.onNodeWithTag("settings").performClick()
        waitFor("journal")
        compose.onNodeWithTag("journal").performScrollTo().performClick()
        waitFor("logArea:technical")
        compose.waitUntil(5_000) {
            compose.onAllNodes(hasText("$mark asked for a passkey, offered 1"), useUnmergedTree = true).fetchSemanticsNodes().isEmpty()
        }
        compose.onNodeWithTag("logArea:technical").performScrollTo().performClick()
        waitFor("logRecord")
        try {
            compose.waitUntil(5_000) {
                compose.onAllNodes(hasText("$mark asked for a passkey, offered 1"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("the technical filter holds the raw record", timeout)
        }
    }

    @Test
    fun theJournalShareButtonSendsTheWholeLogOldestFirst() {
        val mark = "share check ${System.nanoTime()}"
        Diagnostics.log("passkey", "$mark asked for a passkey, offered 1")
        compose.waitUntil(5_000) { Diagnostics.records().any { mark in it.message } }

        compose.onNodeWithTag("settings").performClick()
        waitFor("journal")
        compose.onNodeWithTag("journal").performScrollTo().performClick()
        waitFor("logShare")
        compose.onNodeWithTag("logShare").performClick()

        val file = File(app.cacheDir, "shared/tessera-log.txt")
        compose.waitUntil(10_000) { file.exists() && runCatching { mark in file.readText() }.getOrDefault(false) }
        val uri = androidx.core.content.FileProvider.getUriForFile(app, "${app.packageName}.files", file)
        assertEquals("content", uri.scheme)
        assertEquals("${app.packageName}.files", uri.authority)
        val shared = app.contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText() }
        val lines = shared.trimEnd().lines()
        assertTrue("the shared file holds a known record", lines.any { it.endsWith(" [passkey] $mark asked for a passkey, offered 1") })
        val headings = lines.filter { Regex("""^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z \[[a-z]+\] """).containsMatchIn(it) }
        assertTrue("every record starts with an instant and an area", headings.size >= 2)
        val times = headings.map { java.time.Instant.parse(it.substringBefore(' ')) }
        assertEquals("the records go oldest first", times, times.sorted())
        val device = UiDevice.getInstance(instrumentation)
        val chooser = device.wait(Until.hasObject(By.pkg("com.android.intentresolver")), 10_000) || device.hasObject(By.text("Share journal"))
        assertTrue("the system share sheet opens", chooser)
        device.pressBack()
    }

    @Test
    fun aCardOpensAsACardThatCopiesWhatIsTappedAndTurnsOver() {
        runBlocking {
            app.vault.create(
                Kind.CARD,
                listOf(
                    FieldValue("title", "Travel card", false),
                    FieldValue("card.holder", "Jane Doe", false),
                    FieldValue("card.number", "4111111111111111", true),
                    FieldValue("card.expiry", "0429", false),
                    FieldValue("card.cvv", "123", true),
                    FieldValue("card.pin", "4321", true),
                ),
                null,
            )
        }
        fun copied(): String? {
            var text: String? = null
            instrumentation.runOnMainSync {
                text = compose.activity.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
            }
            return text
        }
        waitFor("entry:Travel card")
        compose.onNodeWithTag("entry:Travel card").performClick()
        waitFor("cardFront")
        assertEquals("•••• •••• •••• 1111", text("card:card.number"))
        compose.onNodeWithTag("card:card.number", useUnmergedTree = true).performClick()
        compose.waitUntil(5_000) { copied() == "4111111111111111" }
        compose.onNodeWithTag("cardReveal").performClick()
        compose.waitUntil(5_000) { text("card:card.number") == "4111 1111 1111 1111" }
        compose.onNodeWithTag("card:card.expiry", useUnmergedTree = true).performClick()
        compose.waitUntil(5_000) { copied() == "0429" }

        compose.onNodeWithTag("copyPin").performClick()
        compose.waitUntil(5_000) { copied() == "4321" }
        compose.onNodeWithTag("cardTurn").performClick()
        waitFor("cardBack")
        compose.onNodeWithTag("card:card.cvv", useUnmergedTree = true).performClick()
        compose.waitUntil(5_000) { copied() == "123" }

        compose.onNodeWithTag("cardBack").performTouchInput { swipeLeft() }
        waitFor("field:card.number")
        waitGone("cardBack")
        compose.onNodeWithTag("cardView").performClick()
        waitFor("cardBack")
    }

    @Test
    fun aPasskeyIsRemovedFromTheEditorOnlyWhenSaved() {
        val id = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Keyed shop", false),
                    FieldValue("username", "me@keyed.example", false),
                    FieldValue("password", "Keyed-Secret-1", true),
                    FieldValue("passkey.rp", "keyed.example", false),
                    FieldValue("passkey.id", "AAEC", false),
                    FieldValue("passkey.user", "dXNlcg", false),
                    FieldValue("passkey.name", "me@keyed.example", false),
                    FieldValue("passkey.key", "AQID", true),
                ),
                null,
            )
        }
        waitFor("entry:Keyed shop")
        compose.onNodeWithTag("entry:Keyed shop").performClick()
        waitFor("field:passkey")
        compose.onNodeWithTag("edit").performClick()
        waitFor("editPasskey")
        compose.onNodeWithTag("removePasskey").performScrollTo().performClick()
        compose.onNodeWithTag("removePasskey").performClick()
        compose.onNodeWithTag("removePasskey").performClick()
        compose.onNodeWithTag("save").performClick()
        waitGone("save")
        waitGone("field:passkey")
        val fields = runBlocking { app.vault.item(id) }.fields.map { it.name }
        assertTrue("the passkey is gone, $fields", fields.none { it.startsWith("passkey.") })
        assertTrue("the login stays, $fields", "username" in fields && "password" in fields)
    }

    @Test
    fun aPasskeyShowsItsDetailsAndExportsOnlyAfterTheMasterPassword() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Exported shop", false),
                    FieldValue("passkey.rp", "exported.example", false),
                    FieldValue("passkey.id", "AAEC", false),
                    FieldValue("passkey.user", "dXNlcg", false),
                    FieldValue("passkey.name", "me@exported.example", false),
                    FieldValue("passkey.key", "AQID", true),
                ),
                null,
            )
        }
        waitFor("entry:Exported shop")
        compose.onNodeWithTag("entry:Exported shop").performClick()
        waitFor("field:passkey")
        assertTrue("the details stay folded until asked for", !compose.exists("exportPasskey"))
        compose.onNodeWithTag("passkeyToggle").performScrollTo().performClick()
        waitFor("exportPasskey")
        compose.onNodeWithTag("exportPasskey").performScrollTo().performClick()
        waitFor("exportPasskeyPassword")
        compose.onNodeWithTag("exportPasskeyPassword").performTextInput("not the password")
        compose.onNodeWithTag("exportPasskeyConfirm").performClick()
        waitFor("exportPasskeyError")
        compose.onNodeWithTag("exportPasskeyPassword").performTextClearance()
        compose.onNodeWithTag("exportPasskeyPassword").performTextInput(password!!)
        compose.onNodeWithTag("exportPasskeyConfirm").performClick()
        val device = UiDevice.getInstance(instrumentation)
        val picker = java.util.regex.Pattern.compile(".*documentsui")
        assertTrue("the system asks where to save the file", device.wait(Until.hasObject(By.pkg(picker)), 15_000))
        device.wait(Until.findObject(By.res("android", "title").pkg(picker)), 15_000) ?: error("the save dialog did not finish loading")
        val closed = System.currentTimeMillis() + 15_000
        while (device.hasObject(By.pkg(picker)) && System.currentTimeMillis() < closed) {
            device.pressBack()
            device.wait(Until.gone(By.pkg(picker)), 2_000)
        }
        assertTrue("the save dialog closes", !device.hasObject(By.pkg(picker)))
        waitFor("field:passkey")
    }

    @Test
    fun cardFieldsAreMaskedWhileTypingAndSavedPlain() {
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Card")
        compose.onNodeWithTag("kind:Card").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("edit:title").performTextInput("Masked card")
        compose.onNodeWithTag("edit:card.number").performTextInput("4111 1111-1111 1111")
        compose.onNodeWithTag("edit:card.expiry").performTextInput("429")
        compose.waitUntil(5_000) { compose.onNodeWithTag("edit:card.expiry").fetchSemanticsNode().config[SemanticsProperties.EditableText].text == "04/29" }
        compose.onNodeWithTag("save").performClick()
        waitGone("save")
        compose.waitUntil(5_000) { app.vault.entries.value.any { it.title == "Masked card" } }
        val card = app.vault.entries.value.single { it.title == "Masked card" }
        val fields = runBlocking { app.vault.item(card.id) }.fields.associate { it.name to it.value }
        assertEquals("4111111111111111", fields["card.number"])
        assertEquals("0429", fields["card.expiry"])
    }

    @Test
    fun aSearchFindsAnEntryByPiecesOfItsTitleAndUsernameInAnyOrder() {
        login("Searchmail", "xoreodor@searchmail.example", "Search-Secret-1")
        login("Searchbank", "someone@bank.example", "Search-Secret-2")
        waitFor("entry:Searchmail")
        compose.onNodeWithTag("search").performTextInput("xore searchm")
        waitGone("entry:Searchbank")
        waitFor("entry:Searchmail")
        compose.onNodeWithTag("search").performTextClearance()
        compose.onNodeWithTag("search").performTextInput("srchbnk")
        waitGone("entry:Searchmail")
        waitFor("entry:Searchbank")
    }

    @Test
    fun savingADuplicateKeepsTheEditsAndOffersTheSavedEntry() {
        val existing = login("Dupe test", "same@example.com", "first-Secret-1")
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("edit:title").performTextInput("Dupe test")
        compose.onNodeWithTag("edit:username").performTextInput("SAME@example.com")
        compose.onNodeWithTag("save").performClick()
        waitFor("keepEditing")
        compose.onNodeWithTag("keepEditing").performClick()
        waitGone("keepEditing")
        compose.onNodeWithTag("edit:title").assert(hasText("Dupe test"))
        compose.onNodeWithTag("save").performClick()
        waitFor("openExisting")
        compose.onNodeWithTag("openExisting").performClick()
        waitFor("title")
        assertEquals("Dupe test", text("title"))
        assertEquals(listOf(existing), app.vault.entries.value.filter { it.title == "Dupe test" }.map { it.id })
        compose.onNodeWithTag("back").performClick()
        waitFor("add")
        compose.onNodeWithTag("add").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("edit:title")
        assertEquals("a new login starts empty after opening the saved entry", "", typed("edit:title"))
        assertEquals("a new login starts without the old username", "", typed("edit:username"))
        compose.onNodeWithTag("cancel").performClick()
        waitFor("add")
    }

    @Test
    fun openingTheSavedLoginFromAnEditedEntryDoesNotLeaveTheEditScreenBehind() {
        login("Edit target", "target@example.com", "target-Secret-1")
        login("Edit source", "source@example.com", "source-Secret-1")
        waitFor("entry:Edit source")
        compose.onNodeWithTag("entry:Edit source").performClick()
        waitFor("edit")
        compose.onNodeWithTag("edit").performClick()
        waitFor("edit:title")
        compose.onNodeWithTag("edit:title").performTextClearance()
        compose.onNodeWithTag("edit:title").performTextInput("Edit target")
        compose.onNodeWithTag("edit:username").performTextClearance()
        compose.onNodeWithTag("edit:username").performTextInput("target@example.com")
        compose.onNodeWithTag("save").performScrollTo().performClick()
        waitFor("openExisting")
        compose.onNodeWithTag("openExisting").performClick()
        waitFor("title")
        assertEquals("Edit target", text("title"))
        waitGone("save")
        compose.onNodeWithTag("back").performClick()
        waitFor("edit")
        assertTrue("the edit screen of the duplicate is gone from the back stack", !compose.exists("save"))
        assertEquals("Edit source", text("title"))
    }

    @Test
    fun groupsAreReorderedByDraggingTheHandleInSettings() {
        val alpha = runBlocking { app.vault.createGroup("Alpha") }
        val beta = runBlocking { app.vault.createGroup("Beta") }
        try {
            waitFor("entries")
            compose.onNodeWithTag("settings").performClick()
            waitFor("groups")
            compose.onNodeWithTag("groups").performClick()
            waitFor("groupRow:Alpha")
            waitFor("groupRow:Beta")
            val distance = compose.onNodeWithTag("groupRow:Beta").fetchSemanticsNode().boundsInRoot.top -
                compose.onNodeWithTag("groupRow:Alpha").fetchSemanticsNode().boundsInRoot.top
            compose.onNodeWithTag("moveGroup:Alpha", useUnmergedTree = true).performTouchInput {
                down(center)
                moveBy(Offset(0f, distance / 2f), delayMillis = 200)
                moveBy(Offset(0f, distance / 2f), delayMillis = 200)
                up()
            }
            compose.waitUntil(5_000) {
                runBlocking { app.vault.groups.value.map { it.name }.filter { it == "Alpha" || it == "Beta" } } == listOf("Beta", "Alpha")
            }
            compose.waitForIdle()
            assertTrue(
                compose.onNodeWithTag("groupRow:Beta").fetchSemanticsNode().boundsInRoot.top <
                    compose.onNodeWithTag("groupRow:Alpha").fetchSemanticsNode().boundsInRoot.top,
            )
        } finally {
            runBlocking {
                runCatching { app.vault.deleteGroup(alpha) }
                runCatching { app.vault.deleteGroup(beta) }
            }
        }
    }

    @Test
    fun groupsAreMadeByPullingThePillsAndEditedByHoldingOne() {
        waitFor("groupPills")
        compose.onNodeWithTag("groupPills").performTouchInput { swipe(Offset(width * 0.9f, centerY), Offset(width * 0.1f, centerY), durationMillis = 600) }
        waitFor("groupName")
        compose.onNodeWithTag("groupName").performTextInput("Pulled")
        compose.onNodeWithTag("saveGroup").performClick()
        waitFor("group:Pulled")
        val pulled = app.vault.groups.value.first { it.name == "Pulled" }
        compose.waitUntil(5_000) { app.filters.group.value == pulled.id }
        compose.onNodeWithTag("group:Pulled").assertIsSelected()

        compose.onNodeWithTag("groupPills").performTouchInput { swipe(Offset(width * 0.9f, centerY), Offset(width * 0.9f - 40f, centerY), durationMillis = 300) }
        compose.waitForIdle()
        assertTrue("a short pull springs back", !compose.exists("groupName"))

        hold("group:Pulled")
        compose.onNodeWithTag("groupMenu:rename").performClick()
        waitFor("groupName")
        assertTrue("renaming a group has no delete button", !compose.exists("deleteGroup"))
        compose.onNodeWithTag("groupName").performTextClearance()
        compose.onNodeWithTag("groupName").performTextInput("Pulled two")
        compose.onNodeWithTag("saveGroup").performClick()
        waitFor("group:Pulled two")

        compose.onNodeWithTag("group:all").performClick()
        hold("group:Pulled two")
        compose.onNodeWithTag("group:Pulled two").assertIsSelected()
        assertTrue(compose.onAllNodes(hasText("New entry here") and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        assertTrue(compose.onAllNodes(hasText("Rename") and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        assertTrue("a real group offers choosing entries and deleting", compose.exists("groupMenu:choose") && compose.exists("groupMenu:delete"))
        assertTrue(compose.onAllNodes(hasText("Pulled two", substring = true) and hasAnyAncestor(hasTestTag("holdMenu")), useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
        compose.onNodeWithTag("groupMenu:new").performClick()
        waitFor("kind:Login")
        compose.onNodeWithTag("kind:Login").performClick()
        waitFor("pick:Pulled two")
        compose.onNodeWithTag("pick:Pulled two").assertIsSelected()
        compose.onNodeWithTag("cancel").performClick()
        waitFor("group:Pulled two")

        hold("group:all")
        assertTrue(
            "All only offers a new entry",
            compose.exists("groupMenu:new") && !compose.exists("groupMenu:choose") && !compose.exists("groupMenu:rename") && !compose.exists("groupMenu:delete"),
        )
        compose.onNodeWithTag("groupMenu:new").performClick()
        waitFor("kind:Login")
        UiDevice.getInstance(instrumentation).pressBack()
        waitGone("kind:Login")

        login("Grouped login", "grouped@example.com", "grouped-Secret-1", pulled.id)
        hold("group:Pulled two")
        compose.onNodeWithTag("groupMenu:delete").performClick()
        waitFor("confirmDeleteGroup")
        assertTrue(compose.onAllNodes(hasText("It has 1 entry."), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        compose.onNodeWithTag("confirmDeleteGroup").performClick()
        waitGone("group:Pulled two")
        compose.waitUntil(5_000) { app.vault.entries.value.any { it.title == "Grouped login" && it.groupId == null } }

        compose.onNodeWithTag("groupPills").performTouchInput { swipe(Offset(width * 0.9f, centerY), Offset(width * 0.1f, centerY), durationMillis = 600) }
        waitFor("groupName")
        compose.onNodeWithTag("groupName").performTextInput("Empty")
        compose.onNodeWithTag("saveGroup").performClick()
        waitFor("group:Empty")
        hold("group:Empty")
        compose.onNodeWithTag("groupMenu:delete").performClick()
        waitFor("confirmDeleteGroup")
        assertTrue("an empty group has no count or choices", !compose.exists("deleteGroupCount") && !compose.exists("deleteMoveTo") && !compose.exists("deleteToTrash"))
        compose.onNodeWithTag("confirmDeleteGroup").performClick()
        waitGone("group:Empty")
    }

    @Test
    fun theSearchAndThePillsSlideAwayWhileScrollingDown() {
        (1..30).forEach { login("Scroll %02d".format(it), "scroll$it@example.com", "scroll-Secret-$it") }
        waitFor("entries")
        compose.waitUntil(5_000) { compose.exists("entry:Scroll 01") }
        fun top() = compose.onNodeWithTag("search").fetchSemanticsNode().boundsInRoot.top
        val shown = top()
        compose.onNodeWithTag("entries").performTouchInput { swipeUp(startY = bottom * 0.8f, endY = bottom * 0.2f, durationMillis = 800) }
        compose.waitForIdle()
        assertTrue("the search slid up", top() < shown - 100f)
        compose.onNodeWithTag("entries").performTouchInput { swipeDown(startY = height * 0.3f, endY = height * 0.6f, durationMillis = 600) }
        compose.waitForIdle()
        assertTrue("a slight scroll up brings it back", top() > shown - 100f)
    }

    @Test
    fun theFiltersResetOnlyAfterBeingAwayForTheAutoLockTime() {
        waitFor("group:Work")
        compose.onNodeWithTag("group:Work").performClick()
        compose.onNodeWithTag("search").performClick()
        waitFor("tagFilter:totp")
        compose.onNodeWithTag("tagFilter:totp").performClick()
        compose.waitUntil(5_000) { app.filters.tag.value == "TOTP" }
        val work = app.filters.group.value
        assertTrue(work != ALL_GROUPS)

        compose.runOnUiThread { app.vault.lock() }
        waitFor("password")
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entries")
        assertEquals("locking does not reset the list", "TOTP", app.filters.tag.value)
        assertEquals(work, app.filters.group.value)

        fun away(millis: Long) {
            compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
            compose.waitUntil(5_000) {
                var state = Lifecycle.State.RESUMED
                instrumentation.runOnMainSync { state = ProcessLifecycleOwner.get().lifecycle.currentState }
                state < Lifecycle.State.STARTED
            }
            val start = app.clock
            app.clock = { start() + millis }
            try {
                compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
                compose.waitForIdle()
            } finally {
                app.clock = start
            }
        }

        away(10_000)
        waitFor("entries")
        assertEquals("a short look away keeps the list", "TOTP", app.filters.tag.value)
        assertEquals(work, app.filters.group.value)
        assertEquals("the vault stays open for a short look away", Stage.Unlocked, app.vault.stage.value)

        away(16 * 60_000L)
        waitFor("password")
        assertEquals("the vault locks after the time chosen in the settings", Stage.Locked, app.vault.stage.value)
        compose.onNodeWithTag("password").performTextInput(password!!)
        compose.onNodeWithTag("password").performImeAction()
        waitFor("entries")
        compose.waitUntil(5_000) { app.filters.tag.value == null }
        assertEquals("", app.filters.query.value)
        assertEquals(ALL_GROUPS, app.filters.group.value)
        assertNull(app.filters.tag.value)
        compose.onNodeWithTag("group:all").assertIsSelected()
    }

    private fun changeReplicaFromAnotherProcess(sql: String) {
        val script = File(app.filesDir, "change.sh")
        script.writeText("sqlite3 files/vault/replica.db \"$sql\" && echo changed")
        try {
            assertEquals("changed", UiDevice.getInstance(instrumentation).executeShellCommand("run-as ${app.packageName} sh files/change.sh").trim())
        } finally {
            script.delete()
        }
    }

    @Test
    fun theHeaderNotesThatAnotherDeviceUsesANewerTessera() {
        waitFor("entries")
        val body = """{"format":2}""".toByteArray()
        val statement = """{"body":"${Base64.encodeToString(body, Base64.NO_WRAP)}","signature":"AA=="}""".toByteArray()
        val digest = MessageDigest.getInstance("SHA-256").digest(statement)
        fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }
        app.vault.beforeSync = { throw NoPeers(emptyList()) }
        runBlocking { runCatching { app.vault.syncNow() } }
        try {
            changeReplicaFromAnotherProcess("INSERT OR REPLACE INTO statements (digest, body) VALUES (x'${hex(digest)}', x'${hex(statement)}');")
            runBlocking { app.vault.reload() }
            compose.waitUntil(15_000) {
                compose.onAllNodes(hasTestTag("syncStatus") and hasText(app.getString(R.string.sync_newer_format)), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithTag("syncStatus", useUnmergedTree = true).assert(hasText(app.getString(R.string.sync_newer_format)))
            UiDevice.getInstance(instrumentation).executeShellCommand("screencap -p /data/local/tmp/sync-format-newer.png")
            compose.onNodeWithTag("syncStatus", useUnmergedTree = true).performClick()
            waitFor("newerFormatHelp")
            compose.onNodeWithTag("newerFormatHelp", useUnmergedTree = true).assert(hasText(app.getString(R.string.newer_format_text)))
            compose.onNodeWithTag("newerFormatUpdate", useUnmergedTree = true).assertIsDisplayed()
            compose.onNode(hasText(app.getString(R.string.newer_format_update)) and hasAnyAncestor(hasTestTag("newerFormatUpdate")), useUnmergedTree = true).assertIsDisplayed()
            compose.onNodeWithTag("newerFormatLater", useUnmergedTree = true).assertIsDisplayed()
            compose.onNode(hasText(app.getString(R.string.newer_format_later)) and hasAnyAncestor(hasTestTag("newerFormatLater")), useUnmergedTree = true).assertIsDisplayed()
            UiDevice.getInstance(instrumentation).executeShellCommand("screencap -p /data/local/tmp/sync-format-newer-dialog.png")
            compose.onNodeWithTag("newerFormatLater").performClick()
            waitGone("newerFormatHelp")
        } finally {
            changeReplicaFromAnotherProcess("DELETE FROM statements WHERE digest = x'${hex(digest)}';")
            runBlocking { app.vault.reload() }
            app.vault.beforeSync = null
        }
        compose.waitUntil(15_000) {
            compose.onAllNodes(hasTestTag("syncStatus") and hasText(app.getString(R.string.sync_newer_format)), useUnmergedTree = true).fetchSemanticsNodes().isEmpty()
        }
    }

    @Test
    fun aSwitchedOffDeviceIsAQuietOfflineLineAndNotAFailureToActOn() {
        val device = UiDevice.getInstance(instrumentation)
        val shots = "/sdcard/Download/wave-9-offline"
        val failed = app.getString(R.string.sync_failed)
        fun offline(vararg names: String): String {
            app.vault.beforeSync = { throw NoPeers(names.toList()) }
            assertTrue("the sync reports nobody reachable", runCatching { runBlocking { app.vault.syncNow(manual = true) } }.exceptionOrNull() is NoPeers)
            val ago = app.getString(R.string.just_now)
            return names.singleOrNull()?.let { app.getString(R.string.sync_offline_one, it, ago) } ?: app.getString(R.string.sync_offline_some, ago)
        }
        fun setTheme(mode: ThemeMode) {
            runBlocking { app.settings.setTheme(mode) }
            val night = mode == ThemeMode.DARK
            compose.waitUntil(15_000) { ((compose.activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) == night }
        }
        try {
            waitFor("entries")
            runBlocking { app.vault.syncNow(manual = true) }
            for ((mode, folder) in listOf(ThemeMode.LIGHT to "light", ThemeMode.DARK to "dark")) {
                setTheme(mode)
                val one = offline("Workstation")
                try {
                    compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("syncStatus") and hasText(one), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                } catch (timeout: ComposeTimeoutException) {
                    throw AssertionError("the header says \"${text("syncStatus")}\" and not \"$one\"", timeout)
                }
                assertTrue("an offline device is not a failure", compose.onAllNodes(hasText(failed), useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
                compose.waitForIdle()
                Thread.sleep(800)
                device.executeShellCommand("mkdir -p $shots/$folder")
                device.executeShellCommand("screencap -p $shots/$folder/01-list.png")
                compose.onNodeWithTag("settings").performClick()
                waitFor("syncNow")
                compose.waitUntil(10_000) { compose.onAllNodes(hasText(one, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                val some = offline("Workstation", "Laptop")
                compose.waitUntil(10_000) { compose.onAllNodes(hasText(some, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
                assertTrue("an offline device is not a failure", compose.onAllNodes(hasText(failed, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
                compose.waitForIdle()
                Thread.sleep(800)
                device.executeShellCommand("screencap -p $shots/$folder/02-settings.png")
                device.pressBack()
                waitFor("entries")
            }
            app.vault.beforeSync = null
            runBlocking { app.vault.syncNow(manual = true) }
            compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("syncStatus") and hasText("offline", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isEmpty() }
        } finally {
            app.vault.beforeSync = null
            runBlocking { app.settings.setTheme(ThemeMode.SYSTEM) }
        }
    }

    @Test
    fun theSyncLineStartsAtTheContentEdge() {
        waitFor("entries")
        val density = app.resources.displayMetrics.density
        val mark = compose.onNodeWithTag("titleMark", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        val title = compose.onNodeWithTag("titleText", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        val sync = compose.onNodeWithTag("syncStatus", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        assertTrue("the mark starts on the content edge: ${mark.left}", Math.abs(mark.left - 20f * density) <= 2f)
        assertTrue("the sync line starts with the mark: ${sync.left} vs ${mark.left}", Math.abs(sync.left - mark.left) <= 1f)
        assertTrue("the sync line sits tight under the title: ${sync.top - title.bottom}", sync.top - title.bottom >= 0f && sync.top - title.bottom <= 6f * density)
    }

    @Test
    fun theOneTimeCodeIsThereWithTheEntryOnTheFirstFrame() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "GitLab", false),
                    FieldValue("username", "octocat", false),
                    FieldValue("password", "secret-pass-1", true),
                    FieldValue("totp", "JBSWY3DPEHPK3PXP", true),
                ),
                null,
            )
        }
        waitFor("entries")
        compose.waitUntil(10_000) { compose.exists("entry:GitLab") }
        compose.onNodeWithTag("entry:GitLab").performClick()
        compose.waitUntil(15_000) { compose.exists("title") }
        assertTrue("the one-time code is already there when the entry appears", compose.exists("totpCode"))
    }
}