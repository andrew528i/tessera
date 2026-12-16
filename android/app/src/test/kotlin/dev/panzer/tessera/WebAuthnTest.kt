package dev.panzer.tessera

import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Caller
import dev.panzer.tessera.credentials.Passkey
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.credentials.StoredPasskey
import dev.panzer.tessera.credentials.WebAuthn
import dev.panzer.tessera.credentials.WebAuthnException
import dev.panzer.tessera.ui.PASSKEY_ID
import dev.panzer.tessera.ui.PASSKEY_KEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.PASSKEY_USER
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.spec.ECGenParameterSpec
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

class WebAuthnTest {
    private val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
    private val credentialId = byteArrayOf(1, 2, 3, 4)
    private val userHandle = byteArrayOf(9, 8)
    private val passkey = Passkey("example.com", credentialId, userHandle, "Jane", pair.private.encoded)
    private val fields = mapOf(
        PASSKEY_RP to "example.com",
        PASSKEY_ID to Base64Url.encode(credentialId),
        PASSKEY_USER to Base64Url.encode(userHandle),
        PASSKEY_NAME to "Jane",
        PASSKEY_KEY to Base64Url.encode(pair.private.encoded),
    )

    @Test
    fun onlyACompleteFieldSetMakesAPasskey() {
        val stored = Passkey.from(fields)
        assertEquals("example.com", stored?.rpId)
        assertEquals(credentialId.toList(), stored?.credentialId?.toList())
        assertEquals(userHandle.toList(), stored?.userHandle?.toList())
        assertEquals("Jane", stored?.userName)
        assertEquals(pair.private.encoded.toList(), stored?.privateKey?.toList())
        assertNull(Passkey.from(fields - PASSKEY_ID))
        assertNull(Passkey.from(fields - PASSKEY_USER))
        assertNull(Passkey.from(fields - PASSKEY_KEY))
        assertNull(Passkey.from(fields - PASSKEY_RP))
        assertNull(Passkey.from(fields + (PASSKEY_RP to "")))
        assertNull(Passkey.from(fields + (PASSKEY_ID to null)))
        assertNull(Passkey.from(fields + (PASSKEY_ID to "not base64!")))
    }

    @Test
    fun theAllowListCarriesDecodableIdentifiers() {
        val allowed = WebAuthn.allowed(request(allow = listOf(Base64Url.encode(credentialId), Base64Url.encode(byteArrayOf(5)), "")))
        assertEquals(listOf(credentialId.toList(), listOf(5.toByte())), allowed.map { it.toList() })
        assertTrue(WebAuthn.allowed(request(allow = null)).isEmpty())
        assertTrue(WebAuthn.allowed(request(allow = listOf("not base64!"))).isEmpty())
    }

    @Test
    fun theSignatureCoversWhatTheCallerSupplied() {
        val browser = JSONObject(WebAuthn.authenticate(request(), Caller("https://example.com", null, null), passkey)).getJSONObject("response")
        val clientData = JSONObject(Base64Url.decode(browser.getString("clientDataJSON")).decodeToString())
        assertEquals("webauthn.get", clientData.getString("type"))
        assertEquals("abc", clientData.getString("challenge"))
        assertEquals("https://example.com", clientData.getString("origin"))
        assertTrue(verifies(browser, WebAuthn.sha256(Base64Url.decode(browser.getString("clientDataJSON")))))

        val app = JSONObject(WebAuthn.authenticate(request(), Caller("https://example.com", null, byteArrayOf(7, 7, 7)), passkey)).getJSONObject("response")
        assertFalse(app.has("clientDataJSON"))
        assertTrue(verifies(app, byteArrayOf(7, 7, 7)))
    }

    @Test
    fun anotherSitesRequestCannotUseThisPasskey() {
        assertReason(WebAuthnException.Reason.NotAllowed) { WebAuthn.authenticate(request(rpId = "other.com"), Caller("https://other.com", null, null), passkey) }
        assertReason(WebAuthnException.Reason.Security) { WebAuthn.authenticate(request(), Caller("https://evil.com", null, null), passkey) }
        assertReason(WebAuthnException.Reason.NotAllowed) { WebAuthn.authenticate(request(allow = listOf(Base64Url.encode(byteArrayOf(6)))), Caller("https://example.com", null, null), passkey) }
    }

    @Test
    fun registerRefusesWhatTheSiteOrTesseraAlreadyHas() {
        val create = JSONObject()
            .put("rp", JSONObject().put("id", "example.com"))
            .put("challenge", "abc")
            .put("user", JSONObject().put("id", Base64Url.encode(userHandle)).put("name", "Jane"))
            .put("pubKeyCredParams", JSONArray(listOf(JSONObject().put("type", "public-key").put("alg", -7))))
        val caller = Caller("https://example.com", null, null)
        val made = WebAuthn.register(create.toString(), caller, emptyList())
        assertEquals("example.com", made.first.rpId)
        assertEquals("Jane", made.first.userName)
        assertTrue(JSONObject(made.second).getJSONObject("response").has("attestationObject"))
        assertReason(WebAuthnException.Reason.InvalidState) { WebAuthn.register(create.put("excludeCredentials", JSONArray(listOf(JSONObject().put("id", Base64Url.encode(credentialId))))).toString(), caller, listOf(StoredPasskey("1", "Example", "example.com", credentialId, "Jane"))) }
        assertReason(WebAuthnException.Reason.NotSupported) { WebAuthn.register(create.put("pubKeyCredParams", JSONArray(listOf(JSONObject().put("type", "public-key").put("alg", -257)))).toString(), caller, emptyList()) }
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

    private fun request(rpId: String? = "example.com", challenge: String = "abc", allow: List<String>? = null): String {
        val json = JSONObject().put("challenge", challenge)
        rpId?.let { json.put("rpId", it) }
        allow?.let { json.put("allowCredentials", JSONArray(it.map { id -> JSONObject().put("id", id) })) }
        return json.toString()
    }

    private fun verifies(response: JSONObject, hash: ByteArray): Boolean = Signature.getInstance("SHA256withECDSA").run {
        initVerify(pair.public)
        update(Base64Url.decode(response.getString("authenticatorData")))
        update(hash)
        verify(Base64Url.decode(response.getString("signature")))
    }

    private inline fun assertReason(reason: WebAuthnException.Reason, block: () -> Unit) {
        val error = runCatching(block).exceptionOrNull()
        assertTrue(error is WebAuthnException && error.reason == reason)
    }
}