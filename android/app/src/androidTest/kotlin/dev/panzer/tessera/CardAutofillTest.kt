package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.data.Stage
import java.util.regex.Pattern
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class CardAutofillTest {
    private companion object {
        val TRAVEL_CARD: Pattern = Pattern.compile("(Fill again: )?Travel card")
    }

    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun form(fields: String) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        shell("am start -W -f 0x10008000 -n ${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.LoginFormActivity --es fields $fields")
        device.wait(Until.findObject(By.textStartsWith("filled:")), 10_000)
            ?: error("the form did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun field(hint: String): UiObject2 =
        device.wait(Until.findObject(By.hint(hint)), 15_000)
            ?: error("no \"$hint\" field, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun pick(text: String): UiObject2 =
        device.wait(Until.findObject(By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun card(): UiObject2 =
        device.wait(Until.findObject(By.text(TRAVEL_CARD)), 15_000)
            ?: error("no Travel card on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun filled(expected: String) {
        device.wait(Until.findObject(By.text("filled: $expected")), 10_000) ?: error("the form does not show $expected but " + device.findObject(By.textStartsWith("filled:"))?.text)
    }

    private fun sheetField(): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no field in the Tessera sheet")

    private fun leave() {
        device.pressBack()
        device.pressBack()
    }

    @Test
    fun checkoutFormsGetTheBillingAddressOfTheChosenCard() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "${InstrumentationRegistry.getInstrumentation().context.packageName}/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
                app.vault.create(
                    Kind.CARD,
                    listOf(
                        FieldValue("title", "Travel card", false),
                        FieldValue("card.holder", "Jane Doe", false),
                        FieldValue("card.number", "4111 1111 1111 1111", true),
                        FieldValue("card.expiry", "08/29", false),
                        FieldValue("card.cvv", "123", true),
                        FieldValue("card.billing.email", "jane@example.com", false),
                        FieldValue("card.billing.phone", "+49 30 1234567", false),
                        FieldValue("card.billing.line1", "Unter den Linden 1", false),
                        FieldValue("card.billing.line2", "Apt 4", false),
                        FieldValue("card.billing.city", "Berlin", false),
                        FieldValue("card.billing.region", "Berlin", false),
                        FieldValue("card.billing.postal", "10117", false),
                        FieldValue("card.billing.country", "Germany", false),
                    ),
                    null,
                )
            }
            val address = "Jane Doe|jane@example.com|+49 30 1234567|Unter den Linden 1|Apt 4|Berlin|Berlin|10117|Germany"

            form("cardhints,billhints")
            field("Card number").click()
            card().click()
            filled("/// card=4111111111111111/Jane Doe/08/29///123 bill=$address")
            leave()

            form("cardwords,billwords")
            field("ZIP code").click()
            card().click()
            filled("/// card=4111111111111111///08/29/123 bill=$address")
            leave()

            form("cardwords,billwords,shipwords")
            field("Card number").click()
            card().click()
            filled("/// card=4111111111111111///08/29/123 bill=$address")
            assertTrue("the delivery address stays empty", !device.hasObject(By.textContains(" ship=")))
            leave()

            form("contact,username,password")
            field("Phone").click()
            assertTrue("a login form with a phone field is not a checkout", device.wait(Until.findObject(By.text(TRAVEL_CARD)), 3_000) == null)
            leave()
        } finally {
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }

    @Test
    fun cardsFillPaymentFormsAndNeverMixWithLogins() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        val target = InstrumentationRegistry.getInstrumentation().context.packageName
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        val keyboard = shell("settings get secure default_input_method").trim()
        val plain = "$target/dev.panzer.tessera.PlainKeyboard"
        shell("ime enable $plain")
        shell("ime set $plain")
        try {
            runBlocking {
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
                app.vault.create(
                    Kind.CARD,
                    listOf(
                        FieldValue("title", "Travel card", false),
                        FieldValue("card.holder", "Jane Doe", false),
                        FieldValue("card.number", "4111 1111 1111 1111", true),
                        FieldValue("card.expiry", "08/29", false),
                        FieldValue("card.cvv", "123", true),
                    ),
                    null,
                )
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Shop login", false),
                        FieldValue("username", "buyer", false),
                        FieldValue("password", "shop-pass-3", true),
                        FieldValue("urls", "androidapp://$target", false),
                    ),
                    null,
                )
            }

            form("cardhints")
            field("Card number").click()
            pick("•••• •••• •••• 1111")
            assertTrue("no login is offered on a card form", !device.hasObject(By.text("Shop login")) && !device.hasObject(By.text("Pick another login")))
            card().click()
            filled("/// card=4111111111111111/Jane Doe/08/29///123")
            leave()

            form("username,password")
            field("Username").click()
            pick("Shop login")
            assertTrue("no card is offered on a login form", !device.hasObject(By.text(TRAVEL_CARD)))
            leave()

            form("lone")
            field("Card number").click()
            card().click()
            filled("/// card=4111111111111111/////")
            leave()

            form("lone,loyalty")
            field("Loyalty card number").click()
            assertTrue("a loyalty card is not a bank card", device.wait(Until.findObject(By.text(TRAVEL_CARD)), 3_000) == null)
            leave()

            form("lone,pin")
            field("PIN").click()
            pick("Shop login")
            assertTrue("a bank that signs in with the card number asks for a login", !device.hasObject(By.text(TRAVEL_CARD)))
            leave()

            app.vault.lock()
            form("cardwords")
            field("Card number").click()
            pick("•••• •••• •••• 1111")
            card().click()
            pick("Master password")
            sheetField().click()
            shell("input text ${password!!.replace(" ", "%s")}")
            pick("Unlock").click()
            filled("/// card=4111111111111111///08/29/123")
            leave()
        } finally {
            shell("settings delete secure autofill_service")
            shell("ime set $keyboard")
            shell("ime disable $plain")
        }
    }
}
