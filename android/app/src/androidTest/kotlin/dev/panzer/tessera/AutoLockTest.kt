package dev.panzer.tessera

import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.LOCK_CHOICES
import dev.panzer.tessera.data.minutes
import uniffi.tessera.LockAfter
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class AutoLockTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val title = "Lock flow"
    private val username = "lock.flow@example.com"
    private val secret = "lock-flow-pass-1"

    private var keyboard = ""
    private var service = ""
    private var savedClock: (() -> Long)? = null
    private var savedLock: LockAfter? = null
    private var now = 1_000_000L

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun waitFor(what: String, millis: Long = 15_000, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + millis
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(50)
        }
    }

    private fun journal(): String = File(app.getExternalFilesDir(null), "logs/tessera.log").takeIf(File::exists)?.readText().orEmpty()

    private fun waitJournal(what: String, millis: Long = 20_000, check: (String) -> Boolean) {
        val deadline = System.currentTimeMillis() + millis
        while (!check(journal())) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(150)
        }
    }

    private fun setLock(mode: LockAfter) {
        runBlocking { app.settings.setLockAfter(mode) }
        waitFor("the lock setting became $mode") { app.vault.lockAfter == mode }
    }

    private fun unlockUi(password: String) {
        runBlocking {
            app.vault.unlock(password)
            app.vault.enter()
        }
        waitFor("the vault is unlocked") { app.vault.stage.value == Stage.Unlocked }
    }

    private fun form(fields: String = "username,password") {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the login form did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected")
    }

    private fun leave() {
        device.pressBack()
        device.pressBack()
    }

    private fun unlockSheet(password: String) {
        pick("Master password")
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no password field")
        device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)).click()
        shell("input text ${password.replace(" ", "%s")}")
        pick("Unlock").click()
    }

    private fun lockThroughChip(password: String, label: String = title) {
        form("username")
        field("Username").click()
        pick(label).click()
        unlockSheet(password)
        filled("$username///")
        leave()
    }

    private fun fillFromChip(fields: String, label: String = title) {
        form(fields)
        if (fields.contains("username")) field("Username").click() else field("Password").click()
        pick(label).click()
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "lock test") }
        savedClock = app.clock
        app.clock = { now }
        savedLock = runBlocking { app.settings.values.first().lockAfter }
        service = shell("settings get secure autofill_service").trim()
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
        unlockUi(password!!)
        if (app.vault.entries.value.none { it.title == title }) {
            runBlocking {
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", title, false),
                        FieldValue("username", username, false),
                        FieldValue("password", secret, true),
                        FieldValue("urls", "androidapp://$target", false),
                    ),
                    null,
                )
            }
        }
        RecentLogins.forget(Target(null, target))
    }

    @After
    fun restore() {
        instrumentation.runOnMainSync { app.vault.lock() }
        savedLock?.let { mode -> runBlocking { app.settings.setLockAfter(mode) } }
        savedClock?.let { app.clock = it }
        RecentLogins.forget(Target(null, target))
        if (service.isEmpty() || service == "null") shell("settings delete secure autofill_service") else shell("settings put secure autofill_service $service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun everyLockSettingLocksForEverySurfaceAtItsTrigger() {
        val password = arguments.getString("password")!!
        val where = Target(null, target)
        val otherApp = Target(null, "com.example.other")
        for (choice in LOCK_CHOICES) {
            setLock(choice)
            unlockUi(password)
            assertTrue("$choice starts unlocked", app.vault.isUnlockedFor(where))
            when {
                choice == LockAfter.LEAVE -> instrumentation.runOnMainSync { app.left() }
                choice == LockAfter.SCREEN_OFF -> instrumentation.runOnMainSync { app.screenOff() }
                choice == LockAfter.RESTART -> {
                    instrumentation.runOnMainSync { app.left() }
                    now += 24 * 60 * 60_000L
                    app.vault.checkLock()
                    assertEquals("$choice ignores leaving and idle time", Stage.Unlocked, app.vault.stage.value)
                    instrumentation.runOnMainSync { app.screenOff() }
                    assertEquals("$choice ignores screen off", Stage.Unlocked, app.vault.stage.value)
                    instrumentation.runOnMainSync { app.vault.lock() }
                }
                else -> {
                    val minutes = choice.minutes!!
                    now += minutes * 60_000L - 1
                    app.vault.checkLock()
                    assertEquals("$choice is still open just before its time", Stage.Unlocked, app.vault.stage.value)
                    now += 1
                    app.vault.checkLock()
                }
            }
            assertEquals("$choice locks the vault", Stage.Locked, app.vault.stage.value)
            assertFalse("$choice locks this app", app.vault.isUnlockedFor(where))
            assertFalse("$choice locks every app", app.vault.isUnlockedFor(otherApp))
            lockThroughChip(password)
        }
    }

    @Test
    fun whileUnlockedByTheSettingTheChipFillsWithoutAsking() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.FIVE_MINUTES)
        unlockUi(password)
        now += 4 * 60_000L
        app.vault.checkLock()
        assertEquals("the vault is still open inside its time", Stage.Unlocked, app.vault.stage.value)
        fillFromChip("username,password")
        filled("$username/$secret//")
        leave()
    }

    @Test
    fun theIdleTimeCountsFromTheLastUseOnAnySurface() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.ONE_MINUTE)
        unlockUi(password)
        now += 30_000L
        instrumentation.runOnMainSync { app.touched() }
        now += 30_000L
        app.vault.checkLock()
        assertEquals("a touch starts the minute again", Stage.Unlocked, app.vault.stage.value)
        now += 30_000L
        instrumentation.runOnMainSync { app.vault.touchSession(Target(null, target)) }
        now += 30_000L
        app.vault.checkLock()
        assertEquals("a fill starts the minute again", Stage.Unlocked, app.vault.stage.value)
        now += 30_001L
        app.vault.checkLock()
        assertEquals("the vault locks once nothing used it for the chosen time", Stage.Locked, app.vault.stage.value)
    }

    @Test
    fun leaveLocksAtOnceAndTheOtherChoicesDoNot() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.LEAVE)
        unlockUi(password)
        instrumentation.runOnMainSync { app.left() }
        assertEquals("leaving Tessera locks at once", Stage.Locked, app.vault.stage.value)

        setLock(LockAfter.ONE_HOUR)
        unlockUi(password)
        instrumentation.runOnMainSync { app.left() }
        now += 59 * 60_000L
        app.vault.checkLock()
        assertEquals("an hour keeps the vault open for now", Stage.Unlocked, app.vault.stage.value)
        now += 60_000L
        app.vault.checkLock()
        assertEquals("the hour ends the vault", Stage.Locked, app.vault.stage.value)
    }

    @Test
    fun aFillSessionKeepsTheVaultOpenForOneTargetAfterTheUnlockSheet() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.LEAVE)
        instrumentation.runOnMainSync { app.vault.lock() }
        form("username")
        field("Username").click()
        pick(title).click()
        unlockSheet(password)
        filled("$username///")
        leave()
        assertEquals("the app screen would still ask to unlock", Stage.Locked, app.vault.stage.value)
        assertTrue("the same app fills without asking again", app.vault.isUnlockedFor(Target(null, target)))
        assertFalse("another app asks again", app.vault.isUnlockedFor(Target(null, "com.example.other")))

        fillFromChip("password")
        filled("/$secret//")
        leave()

        instrumentation.runOnMainSync { app.vault.enterFill(Target(null, "com.example.other")) }
        form("username")
        field("Username").click()
        pick(title).click()
        pick("Master password")
        device.pressBack()
        waitFor("the unlock prompt closed") { !device.hasObject(By.text("Master password")) }
        device.pressBack()
        device.pressBack()

        instrumentation.runOnMainSync { app.vault.lock() }
        now += 10_000L
        runBlocking { app.vault.unlock(password) }
        instrumentation.runOnMainSync { app.vault.enterFill(Target("shop.example.com", "com.android.chrome")) }
        assertTrue("a subdomain of the same site fills without asking", app.vault.isUnlockedFor(Target("www.shop.example.com", "com.android.chrome")))
        assertFalse("another site asks again", app.vault.isUnlockedFor(Target("other.org", "com.android.chrome")))
        assertFalse("another app asks again on the web target", app.vault.isUnlockedFor(Target(null, "com.example.other")))

        now += 59_000L
        instrumentation.runOnMainSync { app.vault.touchSession(Target("www.shop.example.com", "com.android.chrome")) }
        now += 59_000L
        app.vault.checkLock()
        assertTrue("each fill starts the short session again", app.vault.isUnlockedFor(Target("shop.example.com", "com.android.chrome")))
        now += 2_000L
        app.vault.checkLock()
        assertEquals("the session ends shortly after the last fill", Stage.Locked, app.vault.stage.value)
        assertFalse(app.vault.isUnlockedFor(Target("shop.example.com", "com.android.chrome")))
    }

    @Test
    fun theFillSessionLastsFiveMinutesAtMost() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.ONE_MINUTE)
        instrumentation.runOnMainSync { app.vault.lock() }
        runBlocking { app.vault.unlock(password) }
        instrumentation.runOnMainSync { app.vault.enterFill(Target(null, target)) }
        repeat(4) {
            now += 50_000L
            instrumentation.runOnMainSync { app.vault.touchSession(Target(null, target)) }
            app.vault.checkLock()
            assertTrue("a fill keeps the session going", app.vault.isUnlockedFor(Target(null, target)))
        }
        now += 100_000L
        app.vault.checkLock()
        assertEquals("the whole session lasts at most five minutes", Stage.Locked, app.vault.stage.value)
        assertFalse(app.vault.isUnlockedFor(Target(null, target)))
    }

    @Test
    fun openingTesseraEndsTheFillSession() {
        val password = arguments.getString("password")!!
        instrumentation.runOnMainSync { app.vault.lock() }
        runBlocking { app.vault.unlock(password) }
        instrumentation.runOnMainSync { app.vault.enterFill(Target(null, target)) }
        assertTrue(app.vault.isUnlockedFor(Target(null, target)))
        instrumentation.runOnMainSync {
            app.startActivity(Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
        }
        waitFor("the unlock screen is shown") {
            device.hasObject(By.text(app.getString(R.string.unlock_subtitle))) || device.hasObject(By.text(app.getString(R.string.unlock_password)))
        }
        assertEquals("opening Tessera closes the fill session", Stage.Locked, app.vault.stage.value)
        assertFalse(app.vault.isUnlockedFor(Target(null, target)))
        device.pressHome()
    }

    @Test
    fun aHeldSheetKeepsTheVaultThroughTheTimeout() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.ONE_MINUTE)
        unlockUi(password)
        instrumentation.runOnMainSync { app.vault.hold() }
        now += 10 * 60_000L
        app.vault.checkLock()
        assertEquals("an open sheet keeps the vault for its action", Stage.Unlocked, app.vault.stage.value)
        instrumentation.runOnMainSync { app.vault.release() }
        assertEquals("the vault locks once the sheet is gone", Stage.Locked, app.vault.stage.value)
    }

    @Test
    fun aLockedChipOnAUserNameOnlyFormAsksForTheMasterPassword() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.LEAVE)
        unlockUi(password)
        instrumentation.runOnMainSync { app.vault.lock() }
        lockThroughChip(password)
    }

    @Test
    fun aFillSessionCarriesTheCoreUnknownJudgeWhileLocked() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.LEAVE)
        instrumentation.runOnMainSync { app.vault.lock() }
        form("username")
        field("Username").click()
        pick(title).click()
        unlockSheet(password)
        filled("$username///")
        leave()
        assertEquals("the app screen would still ask to unlock", Stage.Locked, app.vault.stage.value)
        assertTrue("the same app fills without asking again", app.vault.isUnlockedFor(Target(null, target)))
        val before = journal().length
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.RealFormActivity --es spec f:input=text,hints=password")
        val formField = device.wait(Until.findObjects(By.clazz("android.widget.EditText")), 15_000)?.firstOrNull()
            ?: error("the unknown form did not open")
        formField.click()
        waitJournal("the unknown form is judged and offered") { text ->
            val segment = text.substring(before.coerceAtMost(text.length))
            segment.contains("decided target=") && segment.contains("offered target=")
        }
        val segment = journal().substring(before.coerceAtMost(journal().length))
        assertTrue(segment, segment.contains("notes=no screen wording; no sign-in or sign-up signal"))
        assertTrue(segment, segment.contains("field role=Password"))
        val decided = Regex("""decided target=.*""").findAll(segment).last().value
        assertTrue(decided, decided.contains("usernames=0 passwords=1"))
        assertTrue("the fill session answers the locked request", decided.contains("locked=false"))
        val offered = Regex("""offered target=.*""").findAll(segment).last().value
        assertTrue(offered, offered.contains("matches=1"))
        assertTrue(offered, offered.contains("generator=false"))
        pick(title).click()
        waitFor("the fill session fills the unknown form without an unlock prompt") {
            device.findObjects(By.clazz("android.widget.EditText")).any { it.text == secret }
        }
        assertFalse("no unlock sheet on a form the fill session covers", device.hasObject(By.text("Master password")))
        leave()
    }

    @Test
    fun aFillSessionEndsOnScreenOffAndManualLock() {
        val password = arguments.getString("password")!!
        instrumentation.runOnMainSync { app.vault.lock() }
        runBlocking { app.vault.unlock(password) }
        instrumentation.runOnMainSync { app.vault.enterFill(Target(null, target)) }
        instrumentation.runOnMainSync { app.screenOff() }
        assertEquals("screen off ends the fill session", Stage.Locked, app.vault.stage.value)

        runBlocking { app.vault.unlock(password) }
        instrumentation.runOnMainSync { app.vault.enterFill(Target(null, target)) }
        instrumentation.runOnMainSync { app.vault.lock() }
        assertEquals("manual lock ends the fill session", Stage.Locked, app.vault.stage.value)
    }
}
