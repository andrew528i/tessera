package dev.panzer.tessera

import android.content.ContentValues
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.BrowserDetection
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ImportShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val link = arguments.getString("link")
    private val hubPassword = arguments.getString("password") ?: "correct horse battery"

    private var setupSeen = 0
    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Shots phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(hubPassword)
                    app.vault.enter()
                }
            }
        }

        override fun after() {
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(LeavesNoEntries()).around(compose)

    private companion object {
        const val APPLE_FILE = "apple-import.csv"
        const val CHROME_FILE = "chrome-import-shots.csv"
    }

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 60_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun waitForText(text: String, millis: Long = 30_000) =
        compose.waitUntil(millis) { compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty() }

    private fun openSettingsRow(tag: String) {
        if (!compose.exists(tag)) {
            compose.onNodeWithTag("settings").performClick()
            waitFor("trashList")
        }
        compose.onNodeWithTag(tag).performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun clickWhenStable(by: BySelector, timeout: Long = 15_000) {
        val deadline = System.currentTimeMillis() + timeout
        while (true) {
            val found = device.wait(Until.findObject(by), timeout) ?: error("$by is missing")
            try {
                found.click()
                return
            } catch (_: StaleObjectException) {
                check(System.currentTimeMillis() < deadline) { "$by kept going stale" }
                device.waitForIdle()
            }
        }
    }

    private fun chooseDownloads() {
        clickWhenStable(By.desc("Show roots"))
        Thread.sleep(400)
        if (!device.wait(Until.hasObject(By.text("Files in Downloads")), 1_000)) {
            clickWhenStable(By.res("android", "title").text("Downloads"))
        }
        assertTrue("the picker shows Downloads", device.wait(Until.hasObject(By.text("Files in Downloads")), 15_000))
        device.wait(Until.gone(By.text("Save to")), 5_000)
    }

    private fun pickFile(name: String) {
        val picker = device.wait(Until.findObject(By.desc("Show roots")), 20_000)
        assertTrue("the file picker opens", picker != null)
        var listed = device.wait(Until.findObject(By.text(name)), 3_000)
        if (listed == null) {
            chooseDownloads()
            listed = device.wait(Until.findObject(By.text(name)), 20_000)
        }
        if (listed == null) error("$name is not offered by the file picker")
        listed.click()
        assertTrue("the file picker did not hand the app back", device.wait(Until.gone(By.desc("Show roots")), 20_000))
    }

    private fun writeDownload(name: String, content: String) {
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            put(MediaStore.Downloads.MIME_TYPE, "text/csv")
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        }
        val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("cannot create $name")
        context.contentResolver.openOutputStream(uri)?.use { it.write(content.toByteArray()) } ?: error("cannot write $name")
    }

    private fun openMain() {
        waitFor("settings")
    }

    private fun shot(name: String) {
        Thread.sleep(350)
        device.waitForIdle()
        val directory = context.getExternalFilesDir(null) ?: context.filesDir
        val file = File(directory, name)
        assertTrue("cannot write $name", device.takeScreenshot(file))
    }

    @Before
    @After
    fun cleanFiles() {
        for (name in listOf(APPLE_FILE, CHROME_FILE)) {
            device.executeShellCommand("content delete --uri content://media/external/downloads --where _display_name='$name'")
            device.executeShellCommand("find /sdcard/Download -name $name -delete")
        }
    }

    @Test
    fun sourceListShowsTheBrowserSourcesAndHints() {
        BrowserDetection.overrideForTests = emptySet()
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceTessera")
            waitFor("sourceApple")
            waitFor("sourceOtherBrowsers")
            assertTrue("no installed browser header without installed browsers", compose.onAllNodes(hasText("Installed on this phone")).fetchSemanticsNodes().isEmpty())
            assertTrue("export hints are not in the source list", compose.onAllNodes(hasText("Chrome → Password Manager → Export")).fetchSemanticsNodes().isEmpty())
            assertTrue("uninstalled browsers start collapsed", !compose.exists("sourceChrome") && !compose.exists("sourceFirefox"))
            assertTrue("Tessera sits in the same tile", compose.exists("sourceTile_Tessera"))
            compose.onNodeWithTag("sourceApple").performScrollTo()
            shot("01-import-sources.png")
            compose.onNodeWithTag("sourceOtherBrowsers").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("sourceChrome")
            waitFor("sourceFirefox")
            waitFor("sourceTile_Firefox")
            compose.onNodeWithTag("sourceChrome").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("importSourceHint")
            waitForText("Chrome → Password Manager → Export")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }

    @Test
    fun installedBrowsersComeFirstWithTheirHintsAndOtherSourcesStayBelow() {
        BrowserDetection.overrideForTests = setOf("com.android.chrome", "com.brave.browser")
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceChrome")
            waitFor("sourceBrave")
            waitFor("sourceOtherBrowsers")
            waitForText("Installed on this phone")
            assertTrue("Brave is offered as an installed browser", compose.exists("sourceBrave"))
            assertTrue("Tessera backup stays under Other", compose.exists("sourceTessera"))
            assertTrue("installed Chrome sits in the common dark tile with a clipped app icon", compose.exists("sourceTile_Chrome") && compose.exists("sourceAppIcon_Chrome"))
            assertTrue("installed Brave sits in the common dark tile", compose.exists("sourceTile_Brave"))
            assertTrue("bundled Tessera logo uses the same tile", compose.exists("sourceTile_Tessera"))
            assertTrue("uninstalled Firefox stays collapsed", !compose.exists("sourceFirefox"))
            shot("04-import-sources-installed.png")
            compose.onNodeWithTag("sourceOtherBrowsers").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("sourceFirefox")
            waitFor("sourceTile_Firefox")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }

    @Test
    fun sourceListInstalledShot() {
        BrowserDetection.overrideForTests = setOf("com.android.chrome", "com.brave.browser")
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceChrome")
            waitFor("sourceBrave")
            waitFor("sourceOtherBrowsers")
            shot("sources-installed.png")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }

    @Test
    fun sourceListNoneShot() {
        BrowserDetection.overrideForTests = emptySet()
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceTessera")
            waitFor("sourceApple")
            waitFor("sourceOtherBrowsers")
            shot("sources-none.png")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }

    @Test
    fun appleReviewShowsTheTotpWarning() {
        openMain()
        writeDownload(
            APPLE_FILE,
            "Title,URL,Username,Password,Notes,OTPAuth\n" +
                "GitHub,https://github.com/,octocat,correct-horse-battery,Personal account,otpauth://totp?secret=JBSWY3DPEHPK3PXP&algorithm=SHA1&digits=6&period=30\n" +
                "Почта,https://mail.example.ru/,Иван,пароль-пример,Заметка,\n" +
                "Notion,https://www.notion.so/login,me@example.com,secret-example,Personal workspace,otpauth://hotp/Notion:me?secret=JBSWY3DPEHPK3PXP&counter=1\n",
        )
        openSettingsRow("importBackup")
        waitFor("sourceApple")
        compose.onNodeWithTag("sourceApple").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        pickFile(APPLE_FILE)
        waitFor("importNext")
        waitForText("Notion")
        waitForText("one-time code kept")
        shot("02-apple-review.png")
    }

    @Test
    fun browserImportGoesToItsOwnGroup() {
        openMain()
        writeDownload(
            CHROME_FILE,
            "name,url,username,password,note\n" +
                "GitHub,https://github.com/login,octocat,correct-horse-battery,Personal account\n" +
                "Router,http://192.168.1.1/,admin,hunter2-example,\n",
        )
        openSettingsRow("importBackup")
        waitFor("sourceOtherBrowsers")
        compose.onNodeWithTag("sourceOtherBrowsers").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("sourceChrome")
        compose.onNodeWithTag("sourceChrome").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importChooseFile")
        compose.onNodeWithTag("importChooseFile").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        pickFile(CHROME_FILE)
        waitFor("importNext")
        waitForText("GitHub")
        compose.onNodeWithTag("importNext").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("importConfirm")
        shot("03-chrome-placement.png")
    }

    @Test
    fun installedVanadiumSourceShowsItsIcon() {
        val packageName = "app.vanadium.browser"
        assumeTrue(
            "Vanadium is not installed on this emulator",
            runCatching { context.packageManager.getApplicationInfo(packageName, 0) }.isSuccess,
        )
        BrowserDetection.overrideForTests = null
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceVanadium")
            assertTrue("Vanadium is offered with its installed icon", compose.exists("sourceTile_Vanadium") && compose.exists("sourceAppIcon_Vanadium"))
            compose.onNodeWithTag("sourceVanadium").performScrollTo()
            shot("15-import-sources.png")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }

    @Test
    fun vanadiumFallbackLogoIsShownWhenNotInstalled() {
        BrowserDetection.overrideForTests = emptySet()
        try {
            openMain()
            openSettingsRow("importBackup")
            waitFor("sourceOtherBrowsers")
            compose.onNodeWithTag("sourceOtherBrowsers").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
            waitFor("sourceVanadium")
            assertTrue("the bundled Vanadium logo is used", compose.exists("sourceTile_Vanadium") && !compose.exists("sourceAppIcon_Vanadium"))
            compose.onNodeWithTag("sourceVanadium").performScrollTo()
            shot("16-import-sources-other.png")
        } finally {
            BrowserDetection.overrideForTests = null
        }
    }
}
