package dev.panzer.tessera

import android.os.Build
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.screens.ScannedCodes
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.GuestStage
import uniffi.tessera.JoinNote
import uniffi.tessera.JoinStage
import uniffi.tessera.Kind
import uniffi.tessera.Target
import uniffi.tessera.Tessera

@RunWith(AndroidJUnit4::class)
class PairingFlowTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val directory = File(app.cacheDir, "pairing-spare")
    private val shots = "/sdcard/Download/pairing"
    private lateinit var spare: Tessera

    @Before
    fun prepare() {
        turnWifiOn()
        device.executeShellCommand("pm grant ${app.packageName} android.permission.CAMERA")
        directory.deleteRecursively()
        spare = Tessera(directory.path)
        runBlocking { if (app.vault.stage.value != Stage.Unpaired) app.reset(PASSWORD) }
        waitFor("joinVault")
    }

    @After
    fun clean() {
        runBlocking { app.settings.setBiometric(true) }
        spare.joinStop()
        spare.guestStop()
        spare.lock()
        directory.deleteRecursively()
        runBlocking { if (app.vault.stage.value != Stage.Unpaired && !app.vault.isHidden()) runCatching { app.reset(PASSWORD) } }
    }

    private fun turnWifiOn() {
        val deadline = System.currentTimeMillis() + 60_000
        while (Addresses.wifi(app) == null) {
            check(System.currentTimeMillis() < deadline) { "the emulator has no Wi-Fi" }
            device.executeShellCommand("svc wifi enable")
            device.executeShellCommand("cmd wifi connect-network AndroidWifi open")
            Thread.sleep(1_000)
        }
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

    private fun click(tag: String) {
        waitFor(tag)
        compose.onNodeWithTag(tag).performClick()
    }

    private fun shot(name: String) {
        Thread.sleep(600)
        device.executeShellCommand("mkdir -p $shots")
        device.executeShellCommand("screencap -p $shots/$name.png")
    }

    private fun entry(title: String) = listOf(FieldValue("title", title, false))

    @Test
    fun thisPhoneScansTheCodeOfANewDeviceAndAddsItAfterOneAnswer() {
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(PASSWORD, "Emulator")
            app.vault.create(Kind.LOGIN, entry("Mail"), null)
            app.vault.enter()
        }
        spare.joinStart("Spare phone")
        val shown = checkNotNull(spare.joinStatus().link)
        click("settings")
        waitFor("devices")
        compose.onNodeWithTag("devices").performScrollTo().performClick()
        click("addDevice")
        waitFor("guestScan")
        shot("host-1-choose")
        ScannedCodes.show("https://example.com")
        click("guestScan")
        waitFor("scanError")
        shot("host-2-wrong-code")
        click("cancelScan")
        ScannedCodes.show(shown)
        click("guestScan")
        waitFor("guestAllow")
        shot("host-3-ask")
        assertEquals("nothing is added before the answer", 1, runBlocking { app.vault.devices() }.size)
        compose.waitUntil(30_000) { spare.joinStatus().stage == JoinStage.CONFIRM }
        assertEquals("Emulator", spare.joinStatus().host)
        click("guestAllow")
        waitFor("guestDone")
        shot("host-4-added")
        assertEquals(JoinStage.JOINED, spare.joinStatus().stage)
        spare.unlock(PASSWORD)
        assertEquals(listOf("Mail"), spare.entries().map { it.title })
        assertFalse("a new name raises no question", compose.exists("twinQuestion"))
        click("guestDone")
        waitFor("device:Spare phone")

        spare.lock()
        spare.wipe()
        spare = Tessera(directory.path)
        spare.joinStart("Spare phone")
        click("addDevice")
        ScannedCodes.show(checkNotNull(spare.joinStatus().link))
        click("guestScan")
        click("guestAllow")
        waitFor("twinQuestion")
        compose.onNodeWithTag("twinQuestion").assertTextEquals(app.getString(R.string.twin_question, "Spare phone"))
        shot("host-5-twin")
        assertEquals("nothing is removed by itself", 3, runBlocking { app.vault.devices() }.size)
        click("twinRemove")
        waitFor("twinSaid")
        assertEquals(2, runBlocking { app.vault.devices() }.size)
        assertTrue(runBlocking { app.vault.devices() }.any { it.fingerprint == spare.fingerprint() })
    }

    private fun openAddDevice() {
        click("settings")
        waitFor("devices")
        compose.onNodeWithTag("devices").performScrollTo().performClick()
        click("addDevice")
        waitFor("guestScan")
    }

    private fun withoutSigner(secret: ByteArray): ByteArray = secret.copyOf(11 + ByteBuffer.wrap(secret, 7, 4).int * 36)

    private fun openByFingerprint(secret: ByteArray) {
        runBlocking {
            app.vault.lock()
            app.vault.unlockWith(secret)
            app.vault.enter()
        }
    }

    private fun openDevices() {
        click("settings")
        waitFor("devices")
        compose.onNodeWithTag("devices").performScrollTo().performClick()
        waitFor("addDevice")
    }

    @Test
    fun aFingerprintFromBeforeTheSigningKeyNeedsThePasswordOnlyOnce() {
        val old = runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.settings.setBiometric(false)
            app.vault.createVault(PASSWORD, "Emulator")
            withoutSigner(app.vault.keySecret())
        }
        openByFingerprint(old.copyOf())
        spare.joinStart("Spare phone")
        openDevices()
        click("addDevice")
        waitFor("passwordOnce")
        assertFalse("nothing is scanned before the phone can add", compose.exists("guestScan"))
        compose.onNodeWithTag("passwordOnce").assertTextEquals(app.getString(R.string.password_once_plain))
        shot("once-1-asked")
        click("onceConfirm")
        waitFor("oncePassword:problem")
        compose.onNodeWithTag("oncePassword").performTextInput("not the password")
        compose.waitUntil(5_000) { !compose.exists("oncePassword:problem") }
        click("onceConfirm")
        waitFor("oncePassword:problem")
        shot("once-2-wrong")
        compose.onNodeWithTag("oncePassword").performTextClearance()
        compose.onNodeWithTag("oncePassword").performTextInput(PASSWORD)
        click("onceConfirm")
        ScannedCodes.show(checkNotNull(spare.joinStatus().link))
        click("guestScan")
        click("guestAllow")
        waitFor("guestDone")
        assertEquals(JoinStage.JOINED, spare.joinStatus().stage)
        assertEquals(2, runBlocking { app.vault.devices() }.size)

        openByFingerprint(runBlocking { app.vault.keySecret() })
        openDevices()
        click("addDevice")
        waitFor("guestScan")
        assertFalse("the renewed fingerprint is enough", compose.exists("passwordOnce"))

        openByFingerprint(old.copyOf())
        runBlocking {
            app.vault.lock()
            app.vault.unlock(PASSWORD)
            app.vault.enter()
        }
        openAddDevice()
        assertFalse("an unlock with the password asks for nothing more", compose.exists("passwordOnce"))

        openByFingerprint(old)
        openDevices()
        click("device:Spare phone")
        waitFor("deviceRename")
        compose.onNodeWithTag("deviceRename").performTextClearance()
        compose.onNodeWithTag("deviceRename").performTextInput("Old phone")
        click("saveDeviceName")
        waitFor("oncePassword")
        shot("once-3-rename")
        compose.onNodeWithTag("oncePassword").performTextInput(PASSWORD)
        click("onceConfirm")
        waitFor("device:Old phone")
        click("device:Old phone")
        click("removeDevice")
        click("confirmRemoveDevice")
        compose.waitUntil(30_000) { !compose.exists("device:Old phone") }
        assertEquals(1, runBlocking { app.vault.devices() }.size)
    }

    @Test
    fun aFingerprintFromBeforeTheSigningKeyResetsThePhoneWithThePassword() {
        openByFingerprint(
            runBlocking {
                app.settings.setSetupSeen(SETUP_VERSION)
                app.vault.createVault(PASSWORD, "Emulator")
                withoutSigner(app.vault.keySecret())
            },
        )
        click("settings")
        waitFor("resetPhone")
        compose.onNodeWithTag("resetPhone").performScrollTo().performClick()
        waitFor("resetReason")
        compose.onNodeWithTag("resetPassword").performTextInput(PASSWORD)
        shot("once-4-reset")
        click("resetConfirm")
        waitFor("joinVault")
        assertEquals(Stage.Unpaired, app.vault.stage.value)
    }

    @Test
    fun onlyAnAnswerOfThePersonIsARefusal() {
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(PASSWORD, "Emulator")
            app.vault.enter()
        }
        spare.joinStart("Spare phone")
        fun ask() {
            openAddDevice()
            ScannedCodes.show(checkNotNull(spare.joinStatus().link))
            click("guestScan")
            waitFor("guestAllow")
            compose.waitUntil(30_000) { spare.joinStatus().stage == JoinStage.CONFIRM }
        }
        ask()
        app.vault.lock()
        compose.waitUntil(60_000) { spare.joinStatus().note != null }
        assertEquals("a lock is no refusal", JoinNote.Lost, spare.joinStatus().note)
        runBlocking {
            app.vault.unlock(PASSWORD)
            app.vault.enter()
        }
        ask()
        click("back")
        compose.waitUntil(60_000) { spare.joinStatus().note == JoinNote.Declined }
        assertEquals(1, runBlocking { app.vault.devices() }.size)
    }

    @Test
    fun onMobileDataThePhoneSaysSoAtOnceAndGoesOnWhenWifiComes() {
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(PASSWORD, "Emulator")
            app.vault.enter()
        }
        spare.joinStart("Spare phone")
        val shown = checkNotNull(spare.joinStatus().link)
        openAddDevice()
        try {
            device.executeShellCommand("su 0 iptables -I OUTPUT -o lo -d 10.0.2.0/24 -j DROP")
            device.executeShellCommand("svc data enable")
            device.executeShellCommand("svc wifi disable")
            waitFor("hint:MOBILE_DATA")
            shot("hint-1-before-the-scan")
            ScannedCodes.show(shown)
            click("guestScan")
            compose.waitUntil(20_000) { !compose.exists("scanner") && compose.exists("hint:MOBILE_DATA") }
            shot("hint-2-mobile-data")
            Thread.sleep(3_000)
            assertFalse("nothing goes on without the network", compose.exists("guestAllow"))
            turnWifiOn()
            compose.waitUntil(30_000) { !compose.exists("hint:MOBILE_DATA") }
        } finally {
            device.executeShellCommand("su 0 iptables -D OUTPUT -o lo -d 10.0.2.0/24 -j DROP")
            turnWifiOn()
        }
        waitFor("guestAllow", 90_000)
        shot("hint-3-goes-on")
        click("guestAllow")
        waitFor("guestDone")
    }

    @Test
    fun aSilentDeviceIsExplainedWhileTesseraKeepsTrying() {
        runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(PASSWORD, "Emulator")
            app.vault.enter()
        }
        spare.joinStart("Spare phone")
        val shown = checkNotNull(spare.joinStatus().link)
        spare.joinStop()
        openAddDevice()
        ScannedCodes.show(shown)
        click("guestScan")
        waitFor("hint:NO_ANSWER")
        shot("hint-4-no-answer")
    }

    @Test
    fun thisNewPhoneShowsACodeNamesTheHostAndMayStartOver() {
        spare.createVault(PASSWORD, "Spare phone")
        spare.create(Kind.LOGIN, entry("Mail"), null)
        click("joinVault")
        waitFor("joinShow")
        shot("guest-1-choose")
        for (round in 1..2) {
            click("joinShow")
            waitFor("joinCode")
            if (round == 1) shot("guest-2-code")
            spare.guestExpect(checkNotNull(runBlocking { app.vault.joinStatus(emptyMap()) }.link))
            waitFor("joinConfirm")
            if (round == 1) shot("guest-3-confirm")
            spare.guestAnswer(true)
            waitFor("password")
            waitFor("joinStartOver")
            assertEquals("Spare phone", app.vault.joinedThrough.value)
            if (round == 1) {
                shot("guest-4-through")
                click("joinStartOver")
                waitFor("joinVault")
                assertFalse("starting over leaves the vault", app.vault.isPaired())
                click("joinVault")
                waitFor("joinShow")
            }
        }
        compose.waitUntil(30_000) { spare.guestStatus()?.stage == GuestStage.JOINED }
        compose.onNodeWithTag("password").performTextInput(PASSWORD)
        click("unlock")
        compose.waitUntil(30_000) { app.vault.stage.value == Stage.Unlocked }
        assertTrue(app.vault.entries.value.any { it.title == "Mail" })
        assertEquals(null, app.vault.joinedThrough.value)
    }

    @Test
    fun aRefusedPhoneIsToldAndGetsANewCode() {
        spare.createVault(PASSWORD, "Spare phone")
        click("joinVault")
        click("joinShow")
        waitFor("joinCode")
        val first = checkNotNull(runBlocking { app.vault.joinStatus(emptyMap()) }.link)
        spare.guestExpect(first)
        waitFor("joinConfirm")
        spare.guestAnswer(false)
        waitFor("joinNote")
        shot("guest-5-declined")
        assertTrue(first != runBlocking { app.vault.joinStatus(emptyMap()) }.link)
        assertEquals(1, spare.peers().size)
    }

    private fun withTower(host: String, address: String, link: String, run: (Tessera, Target) -> Unit) {
        val folder = File(app.cacheDir, "pairing-tower").apply { deleteRecursively() }
        val tower = Tessera(folder.path)
        try {
            tower.pair(link, "Tower", address)
            tower.unlock(PASSWORD)
            val served = tower.serve(checkNotNull(Addresses.wifi(app)))
            tower.sync(listOf(Target(host, "Host", address)))
            run(tower, Target(tower.fingerprint(), "Tower", served))
        } finally {
            tower.stopServing()
            tower.lock()
            folder.deleteRecursively()
        }
    }

    @Test
    fun aThirdDeviceHearsOfTheNewOneFromThisPhoneAtOnce() {
        val invite = runBlocking {
            app.settings.setSetupSeen(SETUP_VERSION)
            app.vault.createVault(PASSWORD, "Emulator")
            app.vault.enter()
            app.vault.invite(checkNotNull(Addresses.wifi(app)), null).link
        }
        val inviter = spare.inviteHost(invite)
        withTower(inviter.fingerprint, inviter.address, invite) { tower, _ ->
            spare.joinStart("Spare phone")
            openAddDevice()
            ScannedCodes.show(checkNotNull(spare.joinStatus().link))
            click("guestScan")
            click("guestAllow")
            click("back")
            compose.waitUntil("the tower hears of the spare phone", 30_000) { tower.peers().any { it.fingerprint == spare.fingerprint() } }
        }
    }

    @Test
    fun aDeviceThatHasNotHeardOfThisPhoneIsWaitedForCalmly() {
        spare.createVault(PASSWORD, "Spare phone")
        val address = spare.serve(checkNotNull(Addresses.wifi(app)))
        withTower(spare.fingerprint(), address, spare.invite(null).link) { tower, target ->
            click("joinVault")
            click("joinShow")
            waitFor("joinCode")
            spare.guestExpect(checkNotNull(runBlocking { app.vault.joinStatus(emptyMap()) }.link))
            waitFor("joinConfirm")
            spare.guestAnswer(true)
            waitFor("password")
            assertEquals("the tower knows itself and the spare phone", 2, tower.peers().size)
            runBlocking { app.settings.setSetupSeen(SETUP_VERSION) }
            compose.onNodeWithTag("password").performTextInput(PASSWORD)
            click("unlock")
            compose.waitUntil("the phone waits for the tower", 30_000) { app.vault.sync.value.waiting == listOf("Tower") }
            assertEquals("waiting is no failure", null, app.vault.sync.value.error)
            waitFor("syncStatus")
            compose.onNodeWithTag("syncStatus").assertTextEquals(app.getString(R.string.sync_waiting_one, "Tower"))
            shot("waiting")
            spare.sync(listOf(target))
            compose.waitUntil("it tries again by itself", 40_000) { app.vault.sync.value.waiting.isEmpty() }
            assertTrue(tower.peers().any { it.name == Build.MODEL })
        }
    }

    private companion object {
        const val PASSWORD = "correct horse battery"
    }
}
