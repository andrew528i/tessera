package dev.panzer.tessera

import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Caller
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.credentials.StoredPasskey
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.EntryPasskey
import uniffi.tessera.Kind
import uniffi.tessera.passkeyAllowed
import uniffi.tessera.passkeyRequestRpId

class WebAuthnTest {
    private val credentialId = byteArrayOf(1, 2, 3, 4)

    @Test
    fun theAllowListCarriesDecodableIdentifiers() {
        val allowed = passkeyAllowed(request(allow = listOf(Base64Url.encode(credentialId), Base64Url.encode(byteArrayOf(5)), "")))
        assertEquals(listOf(credentialId.toList(), listOf(5.toByte())), allowed.map { it.toList() })
        assertTrue(passkeyAllowed(request(allow = null)).isEmpty())
        assertTrue(passkeyAllowed(request(allow = listOf("not base64!"))).isEmpty())
    }

    @Test
    fun onlyTheSiteThatOwnsTheRpIdIsOfferedItsPasskeys() {
        assertEquals("example.com", passkeyRequestRpId(request(), Caller("https://login.example.com", null, null).core()))
        assertEquals("login.example.com", passkeyRequestRpId(request(rpId = null), Caller("https://login.example.com", null, null).core()))
        assertNull(passkeyRequestRpId(request(), Caller("https://evil.com", null, null).core()))
        assertNull(passkeyRequestRpId(request(rpId = "github.io"), Caller("https://me.github.io", null, null).core()))
        assertEquals("an app names its own site, as before", "example.com", passkeyRequestRpId(request(), Caller("android:apk-key-hash:abc", "com.example.app", null).core()))
        assertNull(passkeyRequestRpId("not json", Caller("https://example.com", null, null).core()))
    }

    @Test
    fun aSecondStepKeyIsOfferedOnlyWhenTheSiteNamesIt() {
        val kept = StoredPasskey("1", "Bitwarden", "bitwarden.com", credentialId, "jane", discoverable = false)
        val login = StoredPasskey("2", "Bitwarden", "bitwarden.com", byteArrayOf(9), "jane")
        assertFalse(kept.offered(emptyList()))
        assertTrue(kept.offered(listOf(credentialId)))
        assertTrue(login.offered(emptyList()))
        assertFalse(login.offered(listOf(credentialId)))
    }

    @Test
    fun storedPasskeysComeFromTheListedEntriesSoALockedPhoneCanOfferThem() {
        fun login(id: String, rp: String?, credential: String = Base64Url.encode(credentialId), trashed: ULong? = null) = Entry(
            id = id,
            kind = Kind.LOGIN,
            title = "Login $id",
            username = null,
            urls = emptyList(),
            groupId = null,
            groupName = null,
            hasPassword = false,
            hasTotp = false,
            totpPeriod = null,
            attachments = 0u,
            modified = 0u,
            trashed = trashed,
            used = null,
            tags = emptyList(),
            passkey = rp?.let { EntryPasskey(it, credential, "Jane") },
        )
        val entries = listOf(
            login("1", "example.com"),
            login("2", "other.test"),
            login("3", null),
            login("4", "example.com", trashed = 1u),
            login("5", "example.com", credential = "not base64url!"),
        )
        val stored = Passkeys.stored(entries, "example.com")
        assertEquals(listOf("1"), stored.map { it.entryId })
        assertTrue(stored.single().credentialId.contentEquals(credentialId))
        assertEquals("Jane", stored.single().userName)
        assertEquals(listOf("1", "2"), Passkeys.stored(entries).map { it.entryId })
    }

    private fun request(rpId: String? = "example.com", allow: List<String>? = null): String {
        val json = JSONObject().put("challenge", "abc")
        rpId?.let { json.put("rpId", it) }
        allow?.let { json.put("allowCredentials", JSONArray(it.map { id -> JSONObject().put("id", id) })) }
        return json.toString()
    }
}
