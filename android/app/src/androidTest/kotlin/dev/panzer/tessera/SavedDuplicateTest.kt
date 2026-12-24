package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Caller
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.PasskeySaved

@RunWith(AndroidJUnit4::class)
class SavedDuplicateTest {
    @get:Rule
    val leaves = LeavesNoEntries()

    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication

    @Test
    fun aLoginSavedByAutofillUpdatesTheEntryItWouldDuplicate() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val target = Target("duplicate.savetest.example", null)
        val title = Matcher.title(app, target)
        val existing = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", title, false), FieldValue("username", "me@example.com", false), FieldValue("password", "old-Secret-1", true)),
                null,
            )
        }
        val message = runBlocking { TesseraAutofillService.save(app, target, "ME@example.com", "new-Secret-2") }
        assertEquals(app.getString(R.string.autofill_updated_password, title), message)
        assertEquals(listOf(existing), app.vault.entries.value.filter { it.title == title }.map { it.id })
        val fields = runBlocking { app.vault.item(existing) }.fields.associate { it.name to it.value }
        assertEquals("new-Secret-2", fields["password"])
        assertEquals(Matcher.url(target), fields["urls"])
    }

    @Test
    fun aLoginOfAnotherSiteWithTheSameNameGetsItsOwnEntry() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val target = Target("mail.savetest.example", null)
        val title = Matcher.title(app, target)
        val elsewhere = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", title, false),
                    FieldValue("username", "twin@example.com", false),
                    FieldValue("password", "elsewhere-Secret-1", true),
                    FieldValue("urls", "https://mail.elsewhere.example", false),
                ),
                null,
            )
        }
        val message = runBlocking { TesseraAutofillService.save(app, target, "twin@example.com", "here-Secret-2") }
        val distinct = "$title (mail.savetest.example)"
        assertEquals(app.getString(R.string.autofill_saved, distinct), message)
        val own = app.vault.entries.value.single { it.title == distinct }
        assertEquals("here-Secret-2", runBlocking { app.vault.item(own.id) }.fields.first { it.name == "password" }.value)
        assertEquals("elsewhere-Secret-1", runBlocking { app.vault.item(elsewhere) }.fields.first { it.name == "password" }.value)
    }

    @Test
    fun aChangePasswordFormOnASubdomainUpdatesTheLoginOfTheSite() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val existing = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Example", false),
                    FieldValue("username", "me@example.com", false),
                    FieldValue("password", "current-pass-1", true),
                    FieldValue("urls", "https://example.com", false),
                ),
                null,
            )
        }
        val message = runBlocking { TesseraAutofillService.save(app, Target("accounts.example.com", null), "me@example.com", "changed-pass-2", current = "current-pass-1") }
        assertEquals(app.getString(R.string.autofill_updated_password, "Example"), message)
        assertEquals("changed-pass-2", runBlocking { app.vault.item(existing) }.fields.first { it.name == "password" }.value)
        assertEquals("no duplicate for the subdomain is created", 1, app.vault.entries.value.count { it.id == existing })
        val live = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Live", false),
                    FieldValue("username", "me@live.com", false),
                    FieldValue("password", "live-pass-1", true),
                    FieldValue("urls", "https://live.com", false),
                ),
                null,
            )
        }
        val updated = runBlocking { TesseraAutofillService.save(app, Target("login.live.com", null), "me@live.com", "live-pass-2") }
        assertEquals(app.getString(R.string.autofill_updated_password, "Live"), updated)
        assertEquals("live-pass-2", runBlocking { app.vault.item(live) }.fields.first { it.name == "password" }.value)
        assertEquals(1, app.vault.entries.value.count { it.title == "Live" })
    }

    @Test
    fun savingAsANewLoginCreatesASeparateEntry() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val packageName = InstrumentationRegistry.getInstrumentation().context.packageName
        val linked = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "user@example.com", false),
                    FieldValue("password", "gmail-pass-1", true),
                    FieldValue("urls", "https://mail.google.com\nandroidapp://$packageName", false),
                ),
                null,
            )
        }
        val target = Target(null, packageName)
        val title = Matcher.title(app, target)
        val message = runBlocking { TesseraAutofillService.save(app, target, "user@example.com", "new-pass-2", asNew = true) }
        assertEquals(app.getString(R.string.autofill_saved, title), message)
        assertEquals("the linked login is untouched", "gmail-pass-1", runBlocking { app.vault.item(linked) }.fields.first { it.name == "password" }.value)
        val own = app.vault.entries.value.single { it.title == title && it.id != linked }
        assertEquals("new-pass-2", runBlocking { app.vault.item(own.id) }.fields.first { it.name == "password" }.value)
        assertEquals("user@example.com", own.username)
        val again = runBlocking { TesseraAutofillService.save(app, target, "user@example.com", "new-pass-3", asNew = true) }
        assertEquals(app.getString(R.string.autofill_saved, "$title ($packageName)"), again)
        assertEquals("gmail-pass-1", runBlocking { app.vault.item(linked) }.fields.first { it.name == "password" }.value)
        assertEquals("new-pass-2", runBlocking { app.vault.item(own.id) }.fields.first { it.name == "password" }.value)
    }

    @Test
    fun aSignUpNeverOverwritesTheLoginOfAnotherApp() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val packageName = InstrumentationRegistry.getInstrumentation().context.packageName
        val gmail = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "user@example.com", false),
                    FieldValue("password", "gmail-pass-1", true),
                    FieldValue("urls", "https://mail.google.com\nandroidapp://$packageName", false),
                ),
                null,
            )
        }
        val target = Target(null, packageName)
        val made = "signup-Secret-1"
        val message = runBlocking { TesseraAutofillService.save(app, target, "user@example.com", made, signup = true) }
        assertEquals(app.getString(R.string.autofill_saved, Matcher.title(app, target)), message)
        assertEquals("the login of the other app is untouched", "gmail-pass-1", runBlocking { app.vault.item(gmail) }.fields.first { it.name == "password" }.value)
        val own = app.vault.entries.value.single { it.id != gmail && it.username == "user@example.com" }
        assertEquals(made, runBlocking { app.vault.item(own.id) }.fields.first { it.name == "password" }.value)
    }

    @Test
    fun aLoginThatAppearsAfterTheConfirmedSignUpJoinsThatLogin() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val packageName = InstrumentationRegistry.getInstrumentation().context.packageName
        val target = Target(null, packageName)
        val made = "generated-Secret-2"
        val first = runBlocking { TesseraAutofillService.save(app, target, null, made, signup = true) }
        assertEquals(app.getString(R.string.autofill_saved, Matcher.title(app, target)), first)
        val second = runBlocking { TesseraAutofillService.save(app, target, "later@example.com", made, signup = true) }
        val entry = app.vault.entries.value.single { it.username == "later@example.com" }
        assertEquals(app.getString(R.string.autofill_added_login, entry.title), second)
        assertEquals(made, runBlocking { app.vault.item(entry.id) }.fields.first { it.name == "password" }.value)
        assertEquals(1, app.vault.entries.value.count { entry -> runBlocking { app.vault.item(entry.id) }.fields.any { it.name == "password" && it.value == made } })
    }

    @Test
    fun aChangePasswordFormUpdatesOnlyTheLoginHoldingTheCurrentPassword() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val packageName = InstrumentationRegistry.getInstrumentation().context.packageName
        val mine = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Mine", false),
                    FieldValue("username", "me@example.com", false),
                    FieldValue("password", "current-pass-1", true),
                    FieldValue("urls", "androidapp://$packageName", false),
                ),
                null,
            )
        }
        val gmail = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Gmail", false),
                    FieldValue("username", "me@example.com", false),
                    FieldValue("password", "gmail-pass-1", true),
                    FieldValue("urls", "https://mail.google.com", false),
                ),
                null,
            )
        }
        val target = Target(null, packageName)
        val message = runBlocking { TesseraAutofillService.save(app, target, "me@example.com", "changed-pass-2", current = "current-pass-1") }
        assertEquals(app.getString(R.string.autofill_updated_password, "Mine"), message)
        assertEquals("changed-pass-2", runBlocking { app.vault.item(mine) }.fields.first { it.name == "password" }.value)
        assertEquals("gmail-pass-1", runBlocking { app.vault.item(gmail) }.fields.first { it.name == "password" }.value)
        val wrong = runBlocking { TesseraAutofillService.save(app, target, "me@example.com", "changed-pass-3", current = "not-the-current-one") }
        assertEquals("a change form whose current password matches nothing starts a new login", app.getString(R.string.autofill_saved, Matcher.title(app, target)), wrong)
    }

    @Test
    fun aTitleClashWithAnotherSiteNeverOverwritesIt() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val existing = runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Example", false),
                    FieldValue("username", "twin@example.com", false),
                    FieldValue("password", "other-Site-1", true),
                    FieldValue("urls", "https://elsewhere.example", false),
                ),
                null,
            )
        }
        val target = Target("mail.example.com", null)
        val message = runBlocking { TesseraAutofillService.save(app, target, "twin@example.com", "here-Secret-2") }
        assertEquals(app.getString(R.string.autofill_saved, "Example (mail.example.com)"), message)
        assertEquals("the entry of another site is untouched", "other-Site-1", runBlocking { app.vault.item(existing) }.fields.first { it.name == "password" }.value)
        val own = app.vault.entries.value.single { it.title == "Example (mail.example.com)" }
        assertEquals("here-Secret-2", runBlocking { app.vault.item(own.id) }.fields.first { it.name == "password" }.value)
    }

    @Test
    fun aNewPasskeyReplacesTheKeyOfItsAccountAndAnotherSiteGetsItsOwnEntry() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val rp = "keys.savetest.example"
        val caller = Caller("android:apk-key-hash:savetest", "com.example.savetest", null).core()
        fun save(user: String) = runBlocking { app.vault.createPasskey(passkeyRequest(rp, user), caller) }
        val first = save("pk@example.com")
        val second = save("pk@example.com")
        assertEquals(first.title, second.title)
        assertEquals(PasskeySaved.REPLACED, second.saved)
        assertEquals(JSONObject(second.json).getString("id"), Base64Url.encode(Passkeys.stored(app.vault.entries.value, rp).single().credentialId))

        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", first.title, false), FieldValue("username", "other@example.com", false), FieldValue("urls", "https://elsewhere.example", false)),
                null,
            )
        }
        assertEquals("${first.title} ($rp)", save("other@example.com").title)
    }

    private fun passkeyRequest(rp: String, user: String): String = JSONObject()
        .put("rp", JSONObject().put("id", rp).put("name", rp))
        .put("user", JSONObject().put("id", Base64Url.encode(user.toByteArray())).put("name", user))
        .put("challenge", "Y2hhbGxlbmdl")
        .put("pubKeyCredParams", JSONArray(listOf(JSONObject().put("type", "public-key").put("alg", -7))))
        .toString()
}
