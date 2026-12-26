package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class WifiSaveTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val target = InstrumentationRegistry.getInstrumentation().context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private val settings = Target(null, SETTINGS)
    private var keyboard = ""
    private var network = ""

    private companion object {
        const val SETTINGS = "com.android.settings"
    }

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun find(selector: androidx.test.uiautomator.BySelector, what: String): UiObject2 =
        device.wait(Until.findObject(selector), 15_000)
            ?: error("no $what on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun secret(id: String): String? = runBlocking { app.vault.item(id) }.fields.firstOrNull { it.name == "password" }?.value

    private fun waitFor(what: String, check: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 15_000
        while (!check()) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "wifi test")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        shell("am force-stop $SETTINGS")
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        if (network.isNotEmpty()) {
            Regex("""^(\d+)\s+${Regex.escape(network)}(?=\s|$)""", RegexOption.MULTILINE).find(shell("cmd wifi list-networks"))?.let { shell("cmd wifi forget-network ${it.groupValues[1]}") }
            shell("cmd wifi connect-network AndroidWifi open")
            val deadline = System.currentTimeMillis() + 30_000
            while ("Wifi is connected to \"AndroidWifi\"" !in shell("cmd wifi status") && System.currentTimeMillis() < deadline) Thread.sleep(500)
        }
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun aWifiPasswordIsSavedUnderTheNetworkNameAfterUnlocking() {
        network = "Home${System.nanoTime() % 1_000_000}"
        val secretValue = "Wifi-pass-${System.nanoTime() % 100_000}"
        app.vault.lock()
        shell("am start -W -a android.settings.WIFI_SETTINGS")
        val list = find(By.scrollable(true), "the Wi-Fi list")
        list.scrollUntil(Direction.DOWN, Until.findObject(By.text("Add network")))?.click() ?: find(By.text("Add network"), "Add network").click()
        find(By.res(SETTINGS, "ssid"), "the network name field").click()
        shell("input text $network")
        find(By.res(SETTINGS, "security"), "the security choice").click()
        find(By.textContains("WPA2"), "a WPA2 option").click()
        find(By.res(SETTINGS, "password"), "the password field").click()
        device.wait(Until.findObject(By.text("Pick another login")), 2_000)?.let { device.pressBack() }
        shell("input text $secretValue")
        waitFor("the password field holds the whole password") {
            device.findObject(By.res(SETTINGS, "password"))?.text == secretValue
        }
        find(By.res("android", "button1"), "the Save button").click()
        find(By.textStartsWith("Save password to Tessera"), "the offer to save only a password")
        find(By.res("android", "autofill_save_yes"), "the offer to save to Tessera").click()
        find(By.text("Save the Wi-Fi password for $network"), "the Tessera sheet named after the network")
        find(By.clazz("android.widget.EditText").pkg(app.packageName), "the master password field").click()
        val master = arguments.getString("password")!!
        shell("input text ${master.replace(" ", "%s")}")
        waitFor("the master password field holds the whole password") {
            device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName))?.text?.length == master.length
        }
        find(By.text("Unlock"), "Unlock").click()
        find(By.text(app.getString(R.string.autofill_change)), "the saved confirmation")
        waitFor("the password is saved as Wi-Fi $network") {
            app.vault.entries.value.firstOrNull { it.title == "Wi-Fi $network" }?.let { secret(it.id) == secretValue } == true
        }
        assertTrue("no entry is named after the Settings app", app.vault.entries.value.none { it.title == "Settings" })
        assertEquals(network, app.vault.entries.value.single { it.title == "Wi-Fi $network" }.username)
    }

    @Test
    fun aNetworkPickedFromTheListIsSavedUnderItsName() {
        val fake = arguments.getString("fakeNetwork")
        assumeTrue("needs a network faked on the emulator, run make check", fake != null)
        network = fake!!
        val secretValue = "Dot-pass-${System.nanoTime() % 100_000}"
        app.vault.lock()
        shell("am start -W -a android.settings.WIFI_SETTINGS")
        val list = find(By.scrollable(true), "the Wi-Fi list")
        val picked = By.descStartsWith("$network,")
        val deadline = System.currentTimeMillis() + 30_000
        while (device.findObject(picked) == null && System.currentTimeMillis() < deadline) {
            shell("cmd wifi start-scan")
            list.scroll(Direction.DOWN, 0.5f)
            device.wait(Until.findObject(picked), 3_000)
        }
        find(picked, "the network \"$network\" in the list").click()
        find(By.res(SETTINGS, "password"), "the password field").click()
        device.wait(Until.findObject(By.text("Pick another login")), 2_000)?.let { device.pressBack() }
        shell("input text $secretValue")
        waitFor("the password field holds the whole password") {
            device.findObject(By.res(SETTINGS, "password"))?.text == secretValue
        }
        find(By.res("android", "button1"), "the Connect button").click()
        find(By.res("android", "autofill_save_yes"), "the offer to save to Tessera").click()
        find(By.text("Save the Wi-Fi password for $network"), "the Tessera sheet named after the network")
        find(By.clazz("android.widget.EditText").pkg(app.packageName), "the master password field").click()
        val master = arguments.getString("password")!!
        shell("input text ${master.replace(" ", "%s")}")
        waitFor("the master password field holds the whole password") {
            device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName))?.text?.length == master.length
        }
        find(By.text("Unlock"), "Unlock").click()
        find(By.text(app.getString(R.string.autofill_change)), "the saved confirmation")
        waitFor("the password is saved under the network name") {
            app.vault.entries.value.firstOrNull { it.username == network }?.let { secret(it.id) == secretValue } == true
        }
        assertEquals("Wi-Fi $network", app.vault.entries.value.single { it.username == network }.title)
        assertTrue(app.vault.entries.value.none { it.title == "Wi-Fi network" })
    }

    @Test
    fun savingTheSameNetworkAgainUpdatesOneEntryAndRenamesAnOldSettingsEntry() = runBlocking {
        val old = app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", "Settings", false),
                FieldValue("password", "kept-wifi-pass", true),
                FieldValue("urls", "androidapp://$SETTINGS", false),
            ),
            null,
        )
        TesseraAutofillService.save(app, settings, null, "kept-wifi-pass", network = "Dacha")
        assertEquals("Wi-Fi Dacha", app.vault.item(old).entry.title)
        assertEquals("the network name is kept as its own field", "Dacha", app.vault.item(old).entry.username)
        TesseraAutofillService.save(app, settings, null, "new-wifi-pass", network = "Dacha")
        val named = app.vault.entries.value.filter { it.title == "Wi-Fi Dacha" }
        assertEquals("one entry per network", listOf(old), named.map { it.id })
        assertEquals("new-wifi-pass", secret(old))
        TesseraAutofillService.save(app, settings, null, "other-pass", network = "Office")
        assertEquals("other-pass", secret(app.vault.entries.value.single { it.title == "Wi-Fi Office" }.id))
        assertEquals("new-wifi-pass", secret(old))

        TesseraAutofillService.save(app, settings, null, "first-unnamed", network = "")
        TesseraAutofillService.save(app, settings, null, "second-unnamed", network = "")
        val unnamed = app.vault.entries.value.filter { Networks.isUnnamed(it.title) }.map { secret(it.id) }.toSet()
        assertEquals("networks without a known name never overwrite each other", setOf("first-unnamed", "second-unnamed"), unnamed)

        TesseraAutofillService.save(app, settings, null, "first-unnamed", network = "Garage")
        val garage = app.vault.entries.value.single { it.username == "Garage" }
        assertEquals("an unnamed entry gets the name once it is known", "Wi-Fi Garage", garage.title)
        assertEquals("first-unnamed", secret(garage.id))

        app.vault.update(old, listOf(FieldValue("title", "Country house", false)), null)
        TesseraAutofillService.save(app, settings, null, "newest-wifi-pass", network = "Dacha")
        assertEquals("a renamed entry is still found by its network and keeps its name", "Country house", app.vault.item(old).entry.title)
        assertEquals("newest-wifi-pass", secret(old))
    }

    @Test
    fun olderEntriesLearnTheirNetworkNameFromTheTitle() = runBlocking {
        val older = app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", "Wi-Fi Cottage", false),
                FieldValue("password", "cottage-pass", true),
                FieldValue("urls", "androidapp://$SETTINGS", false),
            ),
            null,
        )
        assertEquals(null, app.vault.item(older).entry.username)
        app.vault.lock()
        app.vault.unlock(arguments.getString("password")!!)
        assertEquals("Cottage", app.vault.item(older).entry.username)
    }
}
