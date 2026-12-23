package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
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
class RealFormsTest {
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

    private fun journal(): String = File(app.getExternalFilesDir(null), "logs/tessera.log").takeIf(File::exists)?.readText().orEmpty()

    private fun waitJournal(what: String, check: (String) -> Boolean) {
        val deadline = System.currentTimeMillis() + 20_000
        while (!check(journal())) {
            assertTrue(what, System.currentTimeMillis() < deadline)
            Thread.sleep(150)
        }
    }

    private fun launch(spec: String): Int {
        val before = journal().length
        val encoded = spec.replace("|", "~").replace("(", "%28").replace(")", "%29").replace(" ", "+")
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.RealFormActivity --es spec $encoded")
        device.wait(Until.findObjects(By.clazz("android.widget.EditText")), 15_000)
        return before
    }

    private fun page(name: String, host: String = "shop.example.com"): Int {
        val before = journal().length
        shell("am start -W -f 0x10008000 -n $target/dev.panzer.tessera.WebFormActivity --es page $name --es host $host")
        device.wait(Until.findObject(By.text("web: nothing yet")), 20_000) ?: error("the page did not open")
        return before
    }

    private fun field(index: Int) {
        val fields = device.wait(Until.findObjects(By.clazz("android.widget.EditText")), 15_000) ?: error("no fields")
        fields[index].click()
    }

    private fun input(label: String) {
        val object2 = device.wait(Until.findObject(By.desc(label)), 15_000) ?: device.wait(Until.findObject(By.hint(label)), 5_000)
            ?: error("no \"$label\" input")
        object2.click()
    }

    private fun fresh(before: Int): String {
        waitJournal("the fill request is answered") { text -> text.length > before && text.substring(before).contains("decided target=") && text.substring(before).contains("offered target=") }
        return journal().substring(before.coerceAtMost(journal().length))
    }

    private fun roles(segment: String): List<String> = Regex("""field role=(\w+)""").findAll(segment).map { it.groupValues[1] }.toList()

    private fun decided(segment: String): String = Regex("""decided target=.*""").findAll(segment).last().value

    private fun offered(segment: String): String = Regex("""offered target=.*""").findAll(segment).last().value

    @Before
    fun prepare() {
        val password = arguments.getString("password")
        val link = arguments.getString("link2")
        assumeTrue("needs a test hub, run make check", password != null && link != null)
        if (app.vault.stage.value == Stage.Unpaired) runBlocking { app.vault.pair(link!!, "autofill test") }
        runBlocking { if (app.vault.stage.value != Stage.Unlocked) { app.vault.unlock(password!!); app.vault.enter() } }
        shell("pm grant ${app.packageName} android.permission.RECEIVE_SMS")
        shell("settings put secure autofill_service ${app.packageName}/dev.panzer.tessera.autofill.TesseraAutofillService")
        keyboard = shell("settings get secure default_input_method").trim()
        shell("ime enable $plain")
        shell("ime set $plain")
    }

    @After
    fun restore() {
        shell("settings delete secure autofill_service")
        if (keyboard.isNotEmpty()) shell("ime set $keyboard")
        shell("ime disable $plain")
    }

    @Test
    fun hintsBeatTheLabelKeywords() {
        val binance = launch("f:hint=Email/Phone (without country code),input=email,hints=username|f:hint=Password,input=password,hints=password")
        field(0)
        val first = fresh(binance)
        assertEquals(listOf("Username", "Password"), roles(first))
        assertTrue(decided(first), decided(first).contains("usernames=1 passwords=1"))
        device.pressBack()

        val bybit = launch("t:real_sign_in|f:hint=Enter email/phone (without code),input=text|f:hint=Password,input=password,hints=password")
        field(0)
        val second = fresh(bybit)
        assertEquals(listOf("Username", "Password"), roles(second))
        assertTrue(offered(second), offered(second).contains("generator=false"))
        device.pressBack()

        val web = page("binance")
        input("Email/Phone (without country code)")
        val third = fresh(web)
        assertEquals(listOf("Username", "Password"), roles(third))
        assertTrue(decided(third), decided(third).contains("usernames=1 passwords=1"))
        device.pressBack()
    }

    @Test
    fun phoneDateAndNameFieldsAreNotUsernames() {
        val before = launch("t:real_sign_in|f:hint=Phone number,input=phone,hints=phoneNumber|f:hint=Month,input=number,hints=bday-month|f:hint=First name,input=text,hints=personGivenName|f:hint=Email,input=email,hints=email|f:hint=Password,input=password,hints=password")
        field(3)
        val segment = fresh(before)
        assertEquals(listOf("Other", "Other", "Other", "Username", "Password"), roles(segment))
        assertTrue(decided(segment), decided(segment).contains("usernames=1 passwords=1"))
        device.pressBack()
    }

    @Test
    fun maskedAccountIdentifiersAreUsernames() {
        val before = launch("f:hint=Account ID,input=password,hints=passwordAuto|f:hint=Account number,input=password,hints=password")
        field(0)
        val segment = fresh(before)
        assertEquals(listOf("Username", "Username"), roles(segment))
        assertTrue(decided(segment), decided(segment).contains("passwords=0"))
        assertTrue(offered(segment), offered(segment).contains("generator=false"))
        device.pressBack()
    }

    private fun judged(spec: String, focus: Int = 0): String {
        val before = launch(spec)
        field(focus)
        waitJournal("$spec is read") { text -> text.length > before && text.substring(before).contains("form activity=") }
        return journal().substring(before).also { device.pressBack() }
    }

    @Test
    fun onlyFieldsWithLoginEvidenceGetSuggestions() {
        val nothing = listOf(
            "bank transfer amount" to ("t:Transfer|f:hint=Recipient,input=text|f:hint=Amount,input=decimal|f:hint=Message to the recipient,input=text" to 1),
            "bank transfer message" to ("t:Transfer|f:hint=Recipient,input=text|f:hint=Amount,input=decimal|f:hint=Message to the recipient,input=text" to 2),
            "bank amount without a label" to ("t:Transfer|f:input=text|f:input=decimal|f:input=text" to 1),
            "bank comment without a label" to ("t:Transfer|f:input=text|f:input=decimal|f:input=text" to 2),
            "six digit amount" to ("t:Transfer|f:input=number,max=6" to 0),
            "chat" to ("f:hint=Message #general,input=message" to 0),
            "russian chat" to ("f:hint=Написать сообщение,input=text" to 0),
            "notes app" to ("f:hint=Title,input=text|f:input=message" to 1),
            "notes title" to ("f:hint=Title,input=text|f:input=message" to 0),
            "search bar" to ("f:hint=Search,input=text" to 0),
            "profile" to ("t:Profile|f:hint=Name,input=personName|f:hint=Email,input=email" to 1),
            "lone field without context" to ("f:input=text" to 0),
            "lone email without context" to ("f:hint=Email,input=email" to 0),
            "recipient email on a sign-in screen" to ("t:real_sign_in|f:hint=Recipient email,input=email,hints=emailAddress" to 0),
            "promo code on a sign-in screen" to ("t:real_sign_in|f:hint=Promo code,input=text" to 0),
            "amount on a sign-in screen" to ("t:real_sign_in|f:hint=Сумма,input=decimal" to 0),
        )
        for ((name, case) in nothing) {
            val (spec, focus) = case
            val segment = judged(spec, focus)
            assertTrue("$name is offered something: ${roles(segment)}", roles(segment).none { it == "Username" || it == "Password" || it == "Code" })
        }
        val email = judged("t:real_sign_in|f:hint=Email,input=email")
        assertEquals("a lone email in a sign-in flow", listOf("Username"), roles(email))
        val unnamed = judged("t:real_sign_in|f:input=text|b:Next")
        assertEquals("an unnamed field on a sign-in screen", listOf("Username"), roles(unnamed))
        val account = judged("f:hint=Account number,input=text|f:hint=Password,input=password,hints=password")
        assertEquals("a password in the form wins over a doubtful label", listOf("Username", "Password"), roles(account))
        val code = judged("t:real_code_sms|f:input=number,max=6")
        assertEquals("a numeric code on a code screen", listOf("Code"), roles(code))
    }

    @Test
    fun aPhoneFieldWithANumberWordAndAPasswordHintIsNotAUsername() {
        val before = launch(
            "t:real_sign_in|f:hint=Phone number,input=phone,hints=current-password|f:hint=Email,input=email,hints=email|f:hint=Password,input=password,hints=password",
        )
        field(1)
        val segment = fresh(before)
        assertEquals(listOf("Other", "Username", "Password"), roles(segment))
        assertTrue(decided(segment), decided(segment).contains("usernames=1 passwords=1"))
        device.pressBack()
    }

    @Test
    fun newPasswordIsReadFromTheScreenAndFromTheHints() {
        val signup = launch("t:real_create_account|f:hint=Email,input=email,hints=email|f:hint=Password,input=password,hints=password")
        field(1)
        val first = fresh(signup)
        assertTrue(decided(first), decided(first).contains("fresh=1"))
        assertTrue(offered(first), offered(first).contains("generator=true"))
        device.pressBack()

        val signin = launch("t:real_sign_in|f:hint=Email,input=email,hints=email|f:hint=Password,input=password,hints=new-password")
        field(1)
        val second = fresh(signin)
        assertTrue(decided(second), decided(second).contains("fresh=0"))
        assertTrue(offered(second), offered(second).contains("generator=false"))
        device.pressBack()

        val plain = launch("t:real_welcome_back|f:hint=Password,input=password,hints=password")
        field(0)
        val third = fresh(plain)
        assertTrue(decided(third), decided(third).contains("fresh=0"))
        assertTrue(offered(third), offered(third).contains("generator=false"))
        device.pressBack()
    }

    @Test
    fun emailCodeIsACodeAndNeverOffersTheSmsWait() {
        val email = launch("t:real_verify_email|t:real_code_email|f:hint=Code,input=number,hints=one-time-code,max=6")
        field(0)
        val first = fresh(email)
        assertEquals(listOf("Code"), roles(first))
        assertTrue(offered(first), offered(first).contains("emailCode=true"))
        device.pressBack()

        val sms = launch("t:real_code_sms|f:hint=Code,input=number,max=6")
        field(0)
        val second = fresh(sms)
        assertEquals(listOf("Code"), roles(second))
        assertTrue(offered(second), offered(second).contains("emailCode=false"))
        device.pressBack()

        val numeric = launch("t:real_verify_email|f:hint=Code,input=numberPassword,max=6")
        field(0)
        val third = fresh(numeric)
        assertEquals(listOf("Code"), roles(third))
        assertTrue(decided(third), decided(third).contains("codes=1"))
        device.pressBack()
    }

    @Test
    fun hiddenAndStaleFieldsAreNotUsed() {
        val before = launch("f:hint=Old password,input=password,vis=gone|f:hint=Stale password,input=password,vis=invisible|f:hint=Email,input=email,hints=username|f:hint=Password,input=password,hints=password")
        field(0)
        val segment = fresh(before)
        assertEquals(listOf("Username", "Password"), roles(segment))
        assertTrue(decided(segment), decided(segment).contains("usernames=1 passwords=1"))
        device.pressBack()

        val web = page("hidden")
        input("Email")
        val pageSegment = fresh(web)
        assertEquals(listOf("Username"), roles(pageSegment))
        assertTrue(pageSegment, pageSegment.contains("hiddenLogins=0"))
        device.pressBack()
    }

    @Test
    fun aBareTextFieldOnASignInScreenIsAUsernameButASearchFieldIsNot() {
        val bare = launch("t:real_sign_in|f:input=text")
        field(0)
        val first = fresh(bare)
        assertEquals(listOf("Username"), roles(first))
        assertTrue(decided(first), decided(first).contains("usernames=1 passwords=0"))
        device.pressBack()

        val search = launch("t:real_sign_in|f:hint=Search,input=text|f:hint=Password,input=password,hints=password")
        field(0)
        val second = fresh(search)
        assertEquals(listOf("Other", "Password"), roles(second))
        assertTrue(decided(second), decided(second).contains("usernames=0 passwords=1"))
        device.pressBack()
    }

    @Test
    fun aNullHintDoesNotBreakTheForm() {
        val before = launch("t:real_sign_in|f:hint=Email,input=email,hints=username;~|f:hint=Password,input=password,hints=password")
        field(0)
        val segment = fresh(before)
        assertEquals(listOf("Username", "Password"), roles(segment))
        assertTrue(decided(segment), decided(segment).contains("usernames=1 passwords=1"))
        device.pressBack()
    }

    @Test
    fun anEntryWithoutAUsernameIsNotOfferedOnAUsernameOnlyScreen() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "No login name", false),
                    FieldValue("password", "only-pass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        val before = launch("f:hint=Email,input=email,hints=username")
        field(0)
        val segment = fresh(before)
        assertTrue(offered(segment), offered(segment).contains("matches=1"))
        waitJournal("the entry without a username is skipped") { journal().substring(before).contains("no dataset for an entry: it has nothing for fields usernames=1 passwords=0") }
        device.pressBack()
    }

    @Test
    fun aLocalPartUsernameFieldIsNotOfferedAnEmail() {
        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Proton login", false),
                    FieldValue("username", "alex.morgan.test@example.com", false),
                    FieldValue("password", "proton-pass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        val before = launch("t:real_create_proton|t:real_username|t:real_proton_me|f:input=text,hints=emailAddress")
        field(0)
        val segment = fresh(before)
        assertTrue(offered(segment), offered(segment).contains("local=true"))
        waitJournal("the saved email is not offered on a local-part field") { journal().substring(before).contains("not offering an entry on a username field with a fixed domain") }
        device.pressBack()
    }

    @Test
    fun tutaTextInputWithNewPasswordHintStaysAUsername() {
        val before = page("tuta")
        input("Username")
        val segment = fresh(before)
        val found = roles(segment)
        assertTrue(segment, found.count { it == "Password" } == 2)
        assertTrue(segment, found.contains("Username"))
        assertTrue(decided(segment), decided(segment).contains("passwords=2 fresh=2"))
        device.pressBack()
    }

    @Test
    fun aSignUpFormOffersOneGeneratorAfterAnEarlierGeneratedPassword() {
        val spec = "t:real_create_account|f:hint=Email,input=email,hints=email|f:hint=Password,input=password,hints=new-password"
        val first = launch(spec)
        field(1)
        val before = fresh(first)
        assertTrue(offered(before), offered(before).contains("generator=true"))
        val strong = device.wait(Until.findObject(By.text("Strong password")), 15_000) ?: error("no Strong password chip")
        strong.click()
        waitJournal("the generated password is remembered") { text -> text.substring(first.coerceAtMost(text.length)).contains("saved the generated password") }
        val close = device.wait(Until.findObject(By.text("Not now")), 3_000)
        if (close != null) close.click() else device.pressBack()
        device.pressBack()
        val second = launch(spec)
        field(1)
        val after = fresh(second)
        assertTrue(offered(after), offered(after).contains("generator=true"))
        assertTrue(offered(after), offered(after).contains("recent=false"))
        device.pressBack()
    }

    @Test
    fun aTextlessPasswordFormOffersStrongPasswordOnlyWithoutASavedLogin() {
        val spec = "f:input=text,hints=emailAddress|f:hint=Password,input=password,hints=password"
        val first = launch(spec)
        field(1)
        val before = fresh(first)
        assertTrue(decided(before), decided(before).contains("fresh=0"))
        assertTrue(decided(before), decided(before).contains("usernames=1 passwords=1"))
        assertTrue(offered(before), offered(before).contains("generator=true"))
        assertTrue(offered(before), offered(before).contains("matches=0"))
        device.pressBack()

        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Saved login", false),
                    FieldValue("username", "alex", false),
                    FieldValue("password", "saved-pass", true),
                    FieldValue("urls", "androidapp://$target", false),
                ),
                null,
            )
        }
        val second = launch(spec)
        field(1)
        val after = fresh(second)
        assertTrue(offered(after), offered(after).contains("matches=1"))
        assertTrue(offered(after), offered(after).contains("generator=false"))
        device.pressBack()
    }
}