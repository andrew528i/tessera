package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Stage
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
import uniffi.tessera.LockAfter

@RunWith(AndroidJUnit4::class)
class LockScenariosTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val target = instrumentation.context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val loginTitle = "Lock scenario"
    private val login = "lock.scenarios@example.com"
    private val secret = "lock-scenario-pass-1"
    private val cardTitle = "Lock scenario card"
    private val cardNumber = "4242 4242 4242 4242"
    private val cardMasked = "•••• •••• •••• 4242"

    private var keyboard = ""
    private var service = ""
    private var savedLock: LockAfter? = null

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun waitFor(what: String, millis: Long = 15_000, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + millis
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(50)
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

    private fun form(fields: String) {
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

    private fun type(hint: String, text: String) {
        field(hint).click()
        if (device.wait(Until.hasObject(By.text("Pick another login")), 1_500)) device.pressBack()
        shell("input text $text")
        waitFor("the \"$hint\" field holds \"$text\"") {
            val shown = runCatching { device.findObject(By.hint(hint))?.text }.getOrNull()
            shown == text || runCatching { device.findObject(By.textStartsWith("filled:"))?.text }.getOrNull()?.contains(text) == true
        }
    }

    private fun sheetField(): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no field in the Tessera sheet")

    private fun unlockSheet(password: String) {
        sheetField().click()
        shell("input text ${password.replace(" ", "%s")}")
        pick("Unlock").click()
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "lock scenario test") }
        savedLock = runBlocking { app.settings.values.first().lockAfter }
        service = shell("settings get secure autofill_service").trim()
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
        unlockUi(password!!)
        runBlocking {
            app.vault.entries.value.filter { it.title == loginTitle || it.username == login || it.title == cardTitle }.forEach { runCatching { app.vault.purge(it.id) } }
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", loginTitle, false),
                    FieldValue("username", login, false),
                    FieldValue("password", secret, true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
            app.vault.create(
                Kind.CARD,
                listOf(
                    FieldValue("title", cardTitle, false),
                    FieldValue("card.holder", "Jane Doe", false),
                    FieldValue("card.number", cardNumber, true),
                    FieldValue("card.expiry", "08/29", false),
                    FieldValue("card.cvv", "123", true),
                ),
                null,
            )
        }
        RecentLogins.forget(Target(null, target))
    }

    @After
    fun restore() {
        instrumentation.runOnMainSync { app.vault.lock() }
        app.vault.clearLockedNotice()
        app.expectingReturn = false
        app.locked.clear()
        savedLock?.let { mode -> runBlocking { app.settings.setLockAfter(mode) } }
        RecentLogins.forget(Target(null, target))
        if (service.isEmpty() || service == "null") shell("settings delete secure autofill_service") else shell("settings put secure autofill_service $service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun lockingWhileTheSaveSheetIsOpenKeepsTheSaveInTheLockedInbox() {
        val password = arguments.getString("password")!!
        val saveUser = "sheet.open@example.com"
        val saveSecret = "sheet-pass-1"
        setLock(LockAfter.THREE_MINUTES)
        unlockUi(password)
        form("username,password")
        type("Username", saveUser)
        type("Password", saveSecret)
        pick("Sign in").click()
        device.wait(Until.findObject(By.res("android", "autofill_save_yes")), 15_000)?.click() ?: error("the save prompt did not appear")
        waitFor("the saved confirmation appears") { device.hasObject(By.text(app.getString(R.string.autofill_change)).pkg(app.packageName)) }
        pick(app.getString(R.string.autofill_change)).click()
        pick(app.getString(R.string.autofill_destination_new))
        waitFor("the unlocked save sheet is open") { device.hasObject(By.text("Save").pkg(app.packageName)) }

        instrumentation.runOnMainSync { app.vault.lock() }

        waitFor("the open save sheet turns into a locked save") {
            device.hasObject(By.text(app.getString(R.string.autofill_sheet_locked)).pkg(app.packageName))
        }
        assertEquals("the lock closes the vault at once", Stage.Locked, app.vault.stage.value)
        pick("Save").click()
        waitFor("the draft is kept on this phone") { app.locked.load().any { it.username == saveUser && it.password == saveSecret } }
        assertEquals("the vault stays locked after the locked save", Stage.Locked, app.vault.stage.value)
        assertTrue("nothing is written to the closed vault", app.vault.entries.value.none { it.username == saveUser })

        unlockUi(password)
        waitFor("the login appears once the user unlocks") {
            app.vault.entries.value.any { it.username == saveUser } &&
                runBlocking {
                    app.vault.entries.value.firstOrNull { it.username == saveUser }?.let { entry ->
                        app.vault.item(entry.id).fields.any { it.name == "password" && it.value == saveSecret }
                    } == true
                }
        }
    }

    @Test
    fun changingTheLockSettingWhileAFormIsOpenTakesEffectOnTheNextFill() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.THREE_MINUTES)
        unlockUi(password)
        form("username,password")
        field("Username").click()
        pick(loginTitle)
        assertTrue("the form offers the login while the setting keeps the vault open", app.vault.isUnlockedFor(Target(null, target)))

        setLock(LockAfter.LEAVE)
        app.expectingReturn = false
        instrumentation.runOnMainSync { app.left() }
        assertEquals("leaving Tessera locks at once with the new setting", Stage.Locked, app.vault.stage.value)

        form("username,password")
        field("Username").click()
        pick(loginTitle).click()
        pick("Master password")
        device.pressBack()
        waitFor("the unlock prompt closed") { !device.hasObject(By.text("Master password")) }
    }

    @Test
    fun screenOffInTheMiddleOfACardFillAsksForTheMasterPasswordAgain() {
        val password = arguments.getString("password")!!
        setLock(LockAfter.SCREEN_OFF)
        unlockUi(password)
        form("cardwords")
        field("Card number").click()
        pick(cardMasked).click()
        filled("/// card=4242424242424242///08/29/123")

        instrumentation.runOnMainSync { app.screenOff() }
        assertEquals("screen off locks the unlocked card fill", Stage.Locked, app.vault.stage.value)
        assertFalse(app.vault.isUnlockedFor(Target(null, target)))

        form("cardwords")
        field("Card number").click()
        pick(cardMasked).click()
        pick("Master password")
        unlockSheet(password)
        filled("/// card=4242424242424242///08/29/123")
        assertTrue("the card fill runs inside a fill session after the unlock", app.vault.isUnlockedFor(Target(null, target)))
    }
}
