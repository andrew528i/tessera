package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentCards
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class CheckoutRebuildTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val target = InstrumentationRegistry.getInstrumentation().context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun visible() = device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() }

    private fun pick(text: String): UiObject2 = device.wait(Until.findObject(By.text(text)), 15_000) ?: error("no \"$text\" on screen, visible: ${visible()}")

    private fun input(label: String): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").hint(label)), 15_000)
            ?: device.wait(Until.findObject(By.desc(label)), 5_000)
            ?: error("no \"$label\" input, visible: ${visible()}")

    private fun shows(pattern: Regex, what: String): String {
        val deadline = System.currentTimeMillis() + 15_000
        while (System.currentTimeMillis() < deadline) {
            device.findObjects(By.textContains("")).mapNotNull { it.text }.firstOrNull { pattern.containsMatchIn(it) }?.let { return it }
            Thread.sleep(200)
        }
        error("$what, visible: ${visible()}")
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        RecentCards.clear()
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.create(
                Kind.CARD,
                listOf(
                    FieldValue("title", "Travel card", false),
                    FieldValue("card.holder", "A PETROSYAN", false),
                    FieldValue("card.number", "4111 1111 1111 1111", true),
                    FieldValue("card.expiry", "08/29", false),
                    FieldValue("card.cvv", "123", true),
                    FieldValue("card.billing.name", "Anna Petrosyan", false),
                    FieldValue("card.billing.phone", "+374 91 482 827", false),
                    FieldValue("card.billing.city", "Yerevan", false),
                    FieldValue("card.billing.country", "Armenia", false),
                ),
                null,
            )
        }
    }

    @After
    fun restore() {
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
        device.pressBack()
    }

    @Test
    fun anAppCheckoutRebuiltByItsCountryIsFilledAgainWithOneTap() {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.CheckoutActivity")
        shows(Regex("^checkout: "), "the checkout did not open")
        input("Card number").click()
        pick("Travel card").click()
        shows(Regex("\\|Armenia\\|.* rebuilt=1$"), "choosing the card's country rebuilds the form")
        input("Card number").click()
        pick("Fill again: Travel card").click()
        val filled = shows(Regex("^checkout: 4111111111111111\\|"), "the second tap fills the rebuilt form")
        assertTrue(
            "every field is filled once, with split names and the national number next to the code picker: $filled",
            filled == "checkout: 4111111111111111|08/29|123|Armenia|Anna|Petrosyan|+374|91 482 827|Yerevan rebuilt=1",
        )
    }

    @Test
    fun aWebCheckoutRebuiltByItsCountryKeepsOneDiallingCode() {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.WebFormActivity --es page checkout")
        shows(Regex("^web: nothing yet"), "the page did not open")
        input("Card number").click()
        pick("Travel card").click()
        shows(Regex("rebuilt=1"), "choosing the card's country rebuilds the page's form")
        input("Card number").click()
        pick("Fill again: Travel card").click()
        val filled = shows(Regex("number=4111111111111111 .*city=Yerevan"), "the second tap fills the rebuilt form")
        assertTrue("first and last name are split: $filled", "first=Anna last=Petrosyan" in filled)
        assertTrue("the country stays: $filled", "country=AM" in filled)
        assertTrue("the phone has its dialling code once: $filled", Regex("phone=(\\+374 )?91 ?482 ?827 ").containsMatchIn(filled))
    }

    @Test
    fun aMaskThatAddsTheDiallingCodeItselfGetsOnlyTheNationalNumber() {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.WebFormActivity --es page masked")
        shows(Regex("^web: nothing yet"), "the page did not open")
        input("Card number").click()
        pick("Travel card").click()
        val filled = shows(Regex("number=4111111111111111 .*phone="), "the card fills the masked checkout")
        assertTrue("the mask's own +374 stays once and the national number follows: $filled", Regex("phone=\\+374 91482827(\\s|$)").containsMatchIn(filled))
    }
}
