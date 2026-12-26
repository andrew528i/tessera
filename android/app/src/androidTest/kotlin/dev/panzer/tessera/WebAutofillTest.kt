package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.Stage
import java.io.File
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
class WebAutofillTest {
    private companion object {
        val SAVE_ANSWERS = listOf("[autofill] saved:", "[autofill] could not save", "[autofill] nothing to save", "[autofill] already saved", "[autofill] added the login")
    }

    @get:Rule
    val clean = LeavesNoEntries()

    @get:Rule
    val service = ServiceOff()

    private val arguments = InstrumentationRegistry.getArguments()
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val target = InstrumentationRegistry.getInstrumentation().context.packageName
    private val plain = "$target/dev.panzer.tessera.PlainKeyboard"
    private var keyboard = ""

    private fun shell(command: String) = device.executeShellCommand(command)

    private fun page(name: String, email: String? = null, host: String? = null) {
        device.wait(Until.findObject(By.text("No thanks")), 1_500)?.click()
        device.wait(Until.gone(By.text("No thanks")), 5_000)
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.WebFormActivity --es page $name" + (email?.let { " --es email $it" } ?: "") + (host?.let { " --es host $it" } ?: ""))
        device.wait(Until.findObject(By.text("web: nothing yet")), 20_000)
            ?: error("the page did not open, ${device.currentPackageName} shows: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun input(label: String): UiObject2 =
        device.wait(Until.findObject(By.clazz("android.widget.EditText").hint(label)), 15_000)
            ?: device.wait(Until.findObject(By.desc(label)), 5_000)
            ?: error("no \"$label\" input, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun pick(text: String, substring: Boolean = false): UiObject2 =
        device.wait(Until.findObject(if (substring) By.textContains(text) else By.text(text)), 15_000)
            ?: error("no \"$text\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })

    private fun journal(): List<String> =
        File(app.getExternalFilesDir(null), "logs/tessera.log").takeIf(File::exists)?.readLines().orEmpty()

    private fun saveIfOffered() {
        val offer = device.wait(Until.findObject(By.res("android:id/autofill_save_yes")), 10_000) ?: return
        acceptSave(offer)
    }

    private fun acceptSave(offer: UiObject2) {
        val before = journal().size
        offer.click()
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            (device.findObject(By.text("Save").pkg(app.packageName)) ?: device.findObject(By.text("Update").pkg(app.packageName)))?.let { button ->
                button.click()
                return
            }
            val lines = journal()
            val fresh = if (lines.size >= before) lines.drop(before) else lines
            if (fresh.any { line -> SAVE_ANSWERS.any { it in line } }) return
            assertTrue("Tessera answers the save request", System.currentTimeMillis() < deadline)
            Thread.sleep(150)
        }
    }

    private fun finishSignUp(button: String) {
        val early = device.wait(Until.findObject(By.res("android:id/autofill_save_yes")), 5_000)
        if (early == null) {
            pick(button).click()
            saveIfOffered()
            return
        }
        acceptSave(early)
    }

    private fun confirmSave(login: String? = null, edit: String? = null) {
        var button = device.wait(Until.findObject(By.text("Save").pkg(app.packageName)), 15_000)
        if (button == null) button = device.findObject(By.text("Update").pkg(app.packageName))
        if (button == null) error("the Tessera save confirmation did not appear, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
        val field = device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName))
        if (login != null) assertEquals("the login is filled in the confirmation", login, field?.text.orEmpty())
        if (edit != null && field != null) field.text = edit
        button.click()
    }

    private fun confirmAfterSubmit(login: String? = null, edit: String? = null) {
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val system = device.findObject(By.res("android", "autofill_save_yes"))
            if (system != null && system.visibleBounds != null && system.visibleBounds.width() > 0) {
                system.click()
                device.wait(Until.gone(By.res("android", "autofill_save_yes")), 5_000)
                continue
            }
            val sheet = device.findObject(By.text("Save").pkg(app.packageName))
                ?: device.findObject(By.text("Update").pkg(app.packageName))
            if (sheet != null && sheet.visibleBounds != null && sheet.visibleBounds.width() > 0) break
            val change = device.findObject(By.text(app.getString(R.string.autofill_change)).pkg(app.packageName))
            val undo = device.findObject(By.text(app.getString(R.string.autofill_undo)).pkg(app.packageName))
            if (change != null && change.visibleBounds != null && change.visibleBounds.width() > 0 && undo != null && undo.visibleBounds != null && undo.visibleBounds.width() > 0) {
                if (login != null) {
                    val shown = device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.joinToString(", ")
                    assertTrue("the confirmation shows the login $login: $shown", shown.contains(login))
                }
                return
            }
            val visible = device.findObjects(By.textContains("")).mapNotNull { runCatching { it.text }.getOrNull() }.filter { it.isNotEmpty() }.joinToString(", ")
            assertTrue("the save confirmation did not appear after submit, visible: $visible", System.currentTimeMillis() < deadline)
            Thread.sleep(100)
        }
        confirmSave(login, edit)
    }

    private fun dismiss() {
        if (device.wait(Until.hasObject(By.text("Pick another login")), 2_000)) device.pressBack()
    }

    private fun echo(): String = device.findObject(By.textStartsWith("web:"))?.text.orEmpty()

    private fun type(field: String, text: String) {
        val deadline = System.currentTimeMillis() + 20_000
        while (true) {
            val typed = echo().substringAfter("$field=", "").substringBefore(' ')
            if (typed == text) return
            assertTrue("the page got $typed while $text was typed", text.startsWith(typed) && System.currentTimeMillis() < deadline)
            shell("input text ${text.removePrefix(typed)}")
            device.wait(Until.findObject(By.textContains("$field=$text")), 2_000)
        }
    }

    private fun shows(expected: String) {
        val deadline = System.currentTimeMillis() + 20_000
        while (expected !in echo()) {
            assertTrue("the page shows $expected, it shows ${echo()}", System.currentTimeMillis() < deadline)
            Thread.sleep(150)
        }
    }

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        runBlocking {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        shell("pm grant ${app.packageName} android.permission.RECEIVE_SMS")
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        RecentLogins.forget(Target("shop.example.com", null))
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun afterAWrongPasswordTheFieldOffersLoginsAgain() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Shop retry", false),
                    FieldValue("username", "retry@shop.example.com", false),
                    FieldValue("password", "retry-pass", true),
                    FieldValue("urls", "https://shop.example.com", false),
                ),
                null,
            )
        }
        page("retry")
        input("Password").click()
        pick("Shop retry").click()
        shows("password=retry-pass")
        pick("Sign in").click()
        pick("Wrong password")
        input("Password").click()
        pick("Shop retry").click()
        shows("password=retry-pass")
        device.pressBack()
    }

    @Test
    fun aShopNeverGetsTheLoginOfItsNeighbourUnderAPublicSuffix() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Alice shop", false),
                    FieldValue("username", "alice@example.com", false),
                    FieldValue("password", "alice-pass", true),
                    FieldValue("urls", "https://alice.myshopify.com", false),
                ),
                null,
            )
        }
        page("retry", host = "alice.myshopify.com")
        input("Password").click()
        pick("Alice shop").click()
        shows("password=alice-pass")
        device.pressBack()
        page("retry", host = "bob.myshopify.com")
        input("Password").click()
        assertTrue("the field is still offered a login picked by hand", device.wait(Until.hasObject(By.text("Pick another login")), 15_000))
        assertTrue("the login of a neighbour is not suggested", !device.hasObject(By.text("Alice shop")))
        device.pressBack()
    }

    @Test
    fun aSiteWithPasskeysOffersToTurnThemOnWhileTesseraIsOffForThem() {
        runBlocking { app.settings.forgetDeclined(listOf(Prompts.SERVICE)) }
        page("passkey")
        input("Email").click()
        pick("Turn on passkeys in Tessera").click()
        pick("Turn on").click()
        assertTrue("the system screen for passwords and passkeys opens", device.wait(Until.hasObject(By.pkg("com.android.settings")), 10_000))
        device.pressBack()
        service.turnOn()
        page("passkey")
        input("Email").click()
        dismiss()
        assertTrue("nothing to turn on any more", !device.hasObject(By.text("Turn on passkeys in Tessera")))
        device.pressBack()
    }

    @Test
    fun signUpSavesTheGeneratedPasswordForTheSiteAfterTheFormIsSent() {
        val existing = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Shop signed in", false),
                    FieldValue("username", "signed-in@shop.example.com", false),
                    FieldValue("password", "kept-pass", true),
                    FieldValue("urls", "https://shop.example.com", false),
                ),
                null,
            )
        }
        RecentLogins.remember(Target("shop.example.com", null), "signed-in@shop.example.com")
        val email = "new${System.nanoTime()}@shop.example.com"
        page("signup")
        input("Email").click()
        dismiss()
        type("email", email)
        input("Create a password").click()
        pick("Strong password").click()
        val made = device.wait(Until.findObject(By.textStartsWith("web: email=$email password=")), 15_000)?.text
            ?.substringAfter("password=")?.substringBefore(' ')?.takeIf { it.isNotEmpty() } ?: error("the page did not get the password")
        shows("password=$made confirm=$made")
        assertTrue("no save sheet while the password is only generated", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        pick("Create account").click()
        confirmAfterSubmit(login = email)
        val deadline = System.currentTimeMillis() + 15_000
        while (app.vault.entries.value.none { entry -> entry.username == email && runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made } }) {
            assertTrue("the new password is saved for the site after the submit", System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
        assertEquals("kept-pass", runBlocking { app.vault.item(existing) }.fields.first { it.name == "password" }.value)
        device.pressBack()
    }

    @Test
    fun aNewPasswordHintBeatsACurrentPasswordIdOnASignUpForm() {
        val email = "figma${System.nanoTime()}@shop.example.com"
        page("figma")
        input("Email").click()
        dismiss()
        type("email", email)
        input("Password").click()
        pick("Strong password").click()
        val made = device.wait(Until.findObject(By.textContains("password=")), 15_000)?.text
            ?.substringAfter("password=")?.substringBefore(' ')?.takeIf { it.isNotEmpty() } ?: error("the page did not get the password")
        shows("password=$made")
        assertTrue("no save sheet before the form is sent", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        pick("Create account").click()
        confirmAfterSubmit(login = email)
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val holding = app.vault.entries.value.filter { entry ->
                runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made }
            }
            if (holding.size == 1 && holding.single().username == email) break
            assertTrue("one login holds the typed email and generated password", System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
        device.pressBack()
    }

    @Test
    fun anEmailTypedBeforeTheStrongPasswordJoinsTheSameLogin() {
        val email = "typed${System.nanoTime()}@shop.example.com"
        page("signup")
        input("Email").click()
        dismiss()
        type("email", email)
        input("Create a password").click()
        pick("Strong password").click()
        val filled = System.currentTimeMillis() + 15_000
        while (echo().substringAfter("password=", "").substringBefore(' ').isEmpty()) {
            assertTrue("the page gets the password, it shows ${echo()}", System.currentTimeMillis() < filled)
            Thread.sleep(150)
        }
        val made = echo().substringAfter("password=").substringBefore(' ')
        assertTrue("no save sheet before the form is sent", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
        pick("Create account").click()
        confirmAfterSubmit(login = email)
        val deadline = System.currentTimeMillis() + 15_000
        while (true) {
            val holding = app.vault.entries.value.filter { entry -> runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made } }
            if (holding.size == 1 && holding.single().username == email) break
            assertTrue("one login holds the email and the password, found ${holding.map { it.username }}", System.currentTimeMillis() < deadline)
            Thread.sleep(200)
        }
        device.pressBack()
    }

    @Test
    fun aSignUpThatAsksForTheEmailFirstEndsWithOneLoginHoldingBoth() {
        listOf("steps", "replaced").forEach { variant ->
            val email = "$variant${System.nanoTime()}@shop.example.com"
            RecentLogins.forget(Target("shop.example.com", null))
            page(variant)
            input("Your email").click()
            dismiss()
            type("email", email)
            pick("Continue").click()
            input("Choose a password").click()
            pick("Strong password").click()
            val made = device.wait(Until.findObject(By.textContains("password=")), 15_000)?.text
                ?.substringAfter("password=")?.substringBefore(' ')?.takeIf { it.isNotEmpty() } ?: error("the $variant page did not get the password")
            assertTrue("no save sheet before the form is sent", !device.wait(Until.hasObject(By.text("Save").pkg(app.packageName)), 800))
            pick("Create account").click()
            confirmAfterSubmit(login = email)
            val deadline = System.currentTimeMillis() + 15_000
            while (true) {
                val holding = app.vault.entries.value.filter { entry -> runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made } }
                if (holding.size == 1 && holding.single().username == email) break
                assertTrue("on the $variant page one login holds the email and the password, found ${holding.map { it.username }}", System.currentTimeMillis() < deadline)
                Thread.sleep(200)
            }
            device.pressBack()
        }
    }

    @Test
    fun signingInWithALoginFromTesseraAfterTypingTheEmailDoesNotOfferToSaveIt() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Shop typed@shop.example.com", false),
                    FieldValue("username", "typed@shop.example.com", false),
                    FieldValue("password", "typed-pass", true),
                    FieldValue("urls", "https://shop.example.com\nandroidapp://$target", false),
                ),
                null,
            )
        }
        page("identifier")
        input("Email").click()
        dismiss()
        type("email", "typed@shop.example.com")
        pick("Next").click()
        input("Password").click()
        pick("Shop typed@shop.example.com").click()
        shows("password=typed-pass")
        pick("Sign in").click()
        assertTrue("signing in with a stored login asks nothing", device.wait(Until.findObject(By.res("android:id/autofill_save_yes")), 5_000) == null)
        device.pressBack()
    }

    @Test
    fun twoStepSignInStaysWithTheAccountChosenFirstAndAnAppWebViewOffersTheSiteLogin() {
        runBlocking {
            listOf("shopper@shop.example.com" to "first-pass", "second@shop.example.com" to "second-pass").forEach { (login, secret) ->
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Shop $login", false),
                        FieldValue("username", login, false),
                        FieldValue("password", secret, true),
                        FieldValue("urls", "https://shop.example.com\nandroidapp://$target", false),
                    ),
                    null,
                )
            }
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Bank only on the web", false),
                    FieldValue("username", "owner", false),
                    FieldValue("password", "bank-pass", true),
                    FieldValue("urls", "https://bank.example.org", false),
                ),
                null,
            )
        }
        page("login")
        input("Email").click()
        pick("Shop second@shop.example.com").click()
        shows("email=second@shop.example.com")
        pick("Next").click()
        input("Password").click()
        pick("Shop second@shop.example.com")
        assertTrue("step two offers only the account from step one", device.findObject(By.text("Shop shopper@shop.example.com")) == null)
        pick("Shop second@shop.example.com").click()
        shows("password=second-pass")
        device.pressBack()

        page("login", host = "bank.example.org")
        input("Email").click()
        device.wait(Until.findObject(By.text("Bank only on the web")), 15_000)
            ?: error("the app's web view offers the website's own login")
        device.pressBack()
    }

    @Test
    fun aCodeThatArrivesAfterTheFieldIsTappedIsFilledInAndBoxesTakeEveryDigit() {
        val password = arguments.getString("password")!!
        app.vault.lock()
        SmsCodes.fresh().forEach { SmsCodes.markUsed(it.code) }
        page("otp")
        input("Code from SMS").click()
        pick("Waiting for the message").click()
        pick("Master password")
        val unlock = device.wait(Until.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)), 15_000) ?: error("no password field")
        unlock.click()
        shell("input text ${password.replace(" ", "%s")}")
        pick("Unlock").click()
        pick("Waiting for the SMS…")
        assertEquals("381604", runBlocking { SmsReceiver.receive(app, "Shop", "Ваш код подтверждения: 381604") }?.code)
        shows("code=381604")
        device.pressBack()

        assertEquals("907315", runBlocking { SmsReceiver.receive(app, "Shop", "Code 907315 for your sign in") }?.code)
        page("boxes")
        input("Digit 1").click()
        pick("Code from SMS").click()
        shows("d1=9 d2=0 d3=7 d4=3 d5=1 d6=5")
        device.pressBack()
    }

    @Test
    fun pickingALoginFromAnAppWebViewLeavesTheEntryUnchanged() {
        val google = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Google", false),
                    FieldValue("username", "me@gmail.com", false),
                    FieldValue("password", "g-pass", true),
                    FieldValue("urls", "https://accounts.google.com", false),
                ),
                null,
            )
        }
        page("login", host = "accounts.google.com")
        input("Email").click()
        pick("Pick another login").click()
        pick("Google").click()
        shows("email=me@gmail.com")
        assertEquals(listOf("https://accounts.google.com"), runBlocking { app.vault.entries.value.first { it.id == google }.urls })
        device.pressBack()
    }
}
