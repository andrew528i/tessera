package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.credentials.Passkey
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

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
    fun aNewPasskeyReplacesTheKeyOfItsAccountAndAnotherSiteGetsItsOwnEntry() {
        assumeTrue("needs an unlocked test vault, run make check", app.vault.stage.value == Stage.Unlocked)
        val rp = "keys.savetest.example"
        fun key(byte: Byte, user: String) = Passkey(rp, byteArrayOf(byte), byteArrayOf(9), user, byteArrayOf(byte, 1))
        val first = runBlocking { Passkeys.save(app.vault, key(1, "pk@example.com")) }
        assertEquals(first, runBlocking { Passkeys.save(app.vault, key(2, "pk@example.com")) })
        assertEquals(listOf<Byte>(2), runBlocking { Passkeys.stored(app.vault, rp) }.single().passkey.credentialId.toList())

        runBlocking {
            app.vault.create(
                Kind.LOGIN,
                listOf(FieldValue("title", first, false), FieldValue("username", "other@example.com", false), FieldValue("urls", "https://elsewhere.example", false)),
                null,
            )
        }
        assertEquals("$first ($rp)", runBlocking { Passkeys.save(app.vault, key(3, "other@example.com")) })
    }
}
