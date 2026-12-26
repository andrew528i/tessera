package dev.panzer.tessera

import android.app.Notification
import android.app.NotificationManager
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.CodeListener
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.SmsCode
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class Wave5NShotsTest {
    private val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val context = instrumentation.context
    private val password = arguments.getString("password") ?: "correct horse battery"
    private val link = arguments.getString("link")
    private val language = app.resources.configuration.locales[0].language
    private val shots = "/sdcard/Download/wave-5-n-shots/$language"
    private val plain = "${context.packageName}/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""
    private var savedListeners = ""

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null)
            runBlocking {
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Shots phone")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password)
                    app.vault.enter()
                }
            }
        }
    }

    private val service = ServiceOff()

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(service).around(unlocked).around(compose)

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 20_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            val shown = runCatching { compose.onAllNodes(androidx.compose.ui.test.isRoot(), useUnmergedTree = true).printToString(Int.MAX_VALUE) }
                .getOrElse { it.message ?: "no tree" }
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n$shown", timeout)
        }
    }

    private fun click(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performClick()
    }

    private fun clickScrolled(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun scrollTo(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performScrollTo()
        compose.waitForIdle()
    }

    private fun capture(name: String) {
        Thread.sleep(350)
        shell("screencap -p $shots/$name")
        assertTrue("cannot write $name", shell("ls $shots/$name").contains(name))
    }

    private fun shot(name: String) {
        compose.waitForIdle()
        capture(name)
    }

    private fun waitFor(what: String, millis: Long = 15_000, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + millis
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
    }

    @Before
    fun start() {
        shell("mkdir -p $shots")
        savedListeners = shell("settings get secure enabled_notification_listeners").trim()
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
        shell("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        shell("pm grant ${context.packageName} android.permission.POST_NOTIFICATIONS")
        shell("appops set ${app.packageName} RECEIVE_SENSITIVE_NOTIFICATIONS allow")
    }

    @Test
    fun capturePermissionRowChipAndNotification() {
        assumeTrue("codes from notifications are only in the full build", BuildConfig.NOTIFICATION_CODES)
        waitFor("settings")
        click("settings")
        waitFor("permissions")
        clickScrolled("permissions")
        waitFor("permissionsSummary")
        scrollTo("permission:codes")
        shot("01-permissions-codes.png")

        shell("cmd notification allow_listener ${app.packageName}/dev.panzer.tessera.data.CodeListener")
        waitFor("the notification listener connects") { CodeListener.allowed(app) && CodeListener.connected }
        SmsCodes.fresh().forEach { SmsCodes.markUsed(it.code) }
        TestNotifications.post(app, "Gmail", "Zoom", "Zoom verification code\n734250 is your verification code", 8201)
        waitFor("the mail code is kept") { SmsCodes.offered().any { it.code == "734250" } }
        val notificationTitle = app.getString(R.string.sms_code_from, "Gmail")
        waitFor("the code notification is shown") {
            app.getSystemService(NotificationManager::class.java).activeNotifications.any {
                it.notification.extras.getString(Notification.EXTRA_TITLE) == notificationTitle
            }
        }
        shell("cmd statusbar expand-notifications")
        device.wait(Until.findObject(By.text(notificationTitle)), 10_000)
            ?: error("the code notification is not in the shade, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
        Thread.sleep(700)
        capture("03-notification.png")
        shell("cmd statusbar collapse")
        Thread.sleep(400)

        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val chipTitle = app.getString(R.string.code_chip, "734250")
        shell("am start -W -f 0x10008000 -n ${context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields code")
        device.wait(Until.findObject(By.hint("Verification code")), 15_000)?.click() ?: error("no verification code field")
        device.wait(Until.findObject(By.textContains("734250")), 15_000) ?: error("the mail code chip did not appear, expected $chipTitle")
        capture("02-chip.png")
        device.pressBack()
        device.pressBack()
    }

    @org.junit.After
    fun leaveClean() {
        shell("cmd statusbar collapse")
        shell("cmd notification disallow_listener ${app.packageName}/dev.panzer.tessera.data.CodeListener")
        shell("appops set ${app.packageName} RECEIVE_SENSITIVE_NOTIFICATIONS default")
        if (savedListeners.isNotEmpty() && savedListeners != "null") {
            shell("settings put secure enabled_notification_listeners $savedListeners")
        } else {
            shell("settings delete secure enabled_notification_listeners")
        }
        shell("settings delete secure autofill_service")
        shell("ime set $keyboard")
        shell("ime disable $plain")
        TestNotifications.cancel(app, 8201)
        app.getSystemService(NotificationManager::class.java).cancelAll()
        SmsCodes.fresh().forEach { SmsCodes.markUsed(it.code) }
    }
}
