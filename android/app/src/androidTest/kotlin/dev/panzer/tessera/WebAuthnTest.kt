package dev.panzer.tessera

import android.content.pm.PackageManager
import androidx.credentials.provider.CallingAppInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Caller
import dev.panzer.tessera.credentials.Passkeys
import java.io.ByteArrayOutputStream
import java.io.File
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.X509EncodedKeySpec
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.PasskeyRefusal
import uniffi.tessera.PasskeySaved
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException

@RunWith(AndroidJUnit4::class)
class WebAuthnTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val directory = File(context.cacheDir, "webauthn-test")
    private lateinit var tessera: Tessera
    private val app = Caller("android:apk-key-hash:abc", "com.example.shop", null)
    private val user = Base64Url.encode("user-1".toByteArray())

    @Before
    fun openVault() {
        directory.deleteRecursively()
        tessera = Tessera(directory.path)
        tessera.createVault("correct horse battery", "Test phone")
    }

    @After
    fun closeVault() {
        tessera.lock()
        tessera.destroy()
        directory.deleteRecursively()
    }

    private fun creation(vararg excluded: ByteArray, algorithms: List<Int> = listOf(-8, -7)) = JSONObject()
        .put("rp", JSONObject().put("id", "example.com").put("name", "Example"))
        .put("user", JSONObject().put("id", user).put("name", "me@example.com").put("displayName", "Me"))
        .put("challenge", "Y2hhbGxlbmdl")
        .put("pubKeyCredParams", JSONArray(algorithms.map { JSONObject().put("type", "public-key").put("alg", it) }))
        .put("excludeCredentials", JSONArray(excluded.map { JSONObject().put("type", "public-key").put("id", Base64Url.encode(it)) }))
        .toString()

    private fun request(rpId: String = "example.com", vararg allowed: ByteArray) = JSONObject()
        .put("rpId", rpId)
        .put("challenge", "YXNzZXJ0")
        .put("allowCredentials", JSONArray(allowed.map { JSONObject().put("type", "public-key").put("id", Base64Url.encode(it)) }))
        .toString()

    private fun coordinate(value: BigInteger): ByteArray {
        val bytes = value.toByteArray().dropWhile { it == 0.toByte() }.toByteArray()
        return ByteArray(32 - bytes.size) + bytes
    }

    private fun verify(publicKey: ByteArray, signed: ByteArray, signature: ByteArray): Boolean {
        val key = KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(publicKey))
        return Signature.getInstance("SHA256withECDSA").run {
            initVerify(key)
            update(signed)
            verify(signature)
        }
    }

    private fun fields(id: String): Map<String, String> = tessera.item(id).fields.associate { it.name to it.value }

    private fun refused(block: () -> Unit): PasskeyRefusal = assertThrows(TesseraException.Refused::class.java, block).reason

    @Test
    fun registrationCarriesAnUncheckedNoneAttestationWithACoseKey() {
        val created = tessera.createPasskey(creation(), app.core())
        assertEquals(PasskeySaved.CREATED, created.saved)
        assertEquals("Example", created.title)
        val credential = JSONObject(created.json)
        val response = credential.getJSONObject("response")
        val stored = fields(created.id)
        assertEquals(stored["passkey.id"], credential.getString("id"))
        assertEquals(credential.getString("id"), credential.getString("rawId"))
        assertEquals("platform", credential.getString("authenticatorAttachment"))
        assertTrue(credential.getJSONObject("clientExtensionResults").getJSONObject("credProps").getBoolean("rk"))
        assertEquals(-7, response.getInt("publicKeyAlgorithm"))
        assertEquals(user, stored["passkey.user"])
        assertEquals("me@example.com", stored["passkey.name"])
        assertTrue(tessera.item(created.id).fields.single { it.name == "passkey.key" }.protected)

        val client = JSONObject(String(Base64Url.decode(response.getString("clientDataJSON"))))
        assertEquals("webauthn.create", client.getString("type"))
        assertEquals("Y2hhbGxlbmdl", client.getString("challenge"))
        assertEquals("android:apk-key-hash:abc", client.getString("origin"))
        assertEquals("com.example.shop", client.getString("androidPackageName"))

        val credentialId = Base64Url.decode(credential.getString("id"))
        val public = KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(Base64Url.decode(response.getString("publicKey")))) as ECPublicKey
        val cose = byteArrayOf(0xA5.toByte(), 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20) + coordinate(public.w.affineX) +
            byteArrayOf(0x22, 0x58, 0x20) + coordinate(public.w.affineY)
        val authenticatorData = Passkeys.sha256("example.com".toByteArray()) + byteArrayOf(0x5D, 0, 0, 0, 0) + ByteArray(16) +
            byteArrayOf(0, 16) + credentialId + cose
        assertArrayEquals(authenticatorData, Base64Url.decode(response.getString("authenticatorData")))
        val attestation = ByteArrayOutputStream().apply {
            write(byteArrayOf(0xA3.toByte(), 0x63) + "fmt".toByteArray() + byteArrayOf(0x64) + "none".toByteArray())
            write(byteArrayOf(0x67) + "attStmt".toByteArray() + byteArrayOf(0xA0.toByte()))
            write(byteArrayOf(0x68) + "authData".toByteArray() + byteArrayOf(0x58, authenticatorData.size.toByte()) + authenticatorData)
        }.toByteArray()
        assertArrayEquals(attestation, Base64Url.decode(response.getString("attestationObject")))
    }

    @Test
    fun assertionsAreSignedForTheSiteAndOnlyForIt() {
        val created = tessera.createPasskey(creation(), app.core())
        val credentialId = Base64Url.decode(JSONObject(created.json).getString("id"))
        val publicKey = Base64Url.decode(JSONObject(created.json).getJSONObject("response").getString("publicKey"))
        val response = JSONObject(tessera.signPasskey(created.id, null, request("example.com", credentialId), app.core())).getJSONObject("response")
        val data = Base64Url.decode(response.getString("authenticatorData"))
        val client = Base64Url.decode(response.getString("clientDataJSON"))
        assertArrayEquals(Passkeys.sha256("example.com".toByteArray()) + byteArrayOf(0x1D, 0, 0, 0, 0), data)
        assertEquals("webauthn.get", JSONObject(String(client)).getString("type"))
        assertArrayEquals("user-1".toByteArray(), Base64Url.decode(response.getString("userHandle")))
        assertTrue(verify(publicKey, data + Passkeys.sha256(client), Base64Url.decode(response.getString("signature"))))

        val browser = Caller("https://login.example.com", null, Passkeys.sha256("browser client data".toByteArray()))
        val signed = JSONObject(tessera.signPasskey(created.id, null, request(), browser.core())).getJSONObject("response")
        assertFalse(signed.has("clientDataJSON"))
        assertTrue(
            verify(publicKey, Base64Url.decode(signed.getString("authenticatorData")) + browser.clientDataHash!!, Base64Url.decode(signed.getString("signature"))),
        )

        assertEquals(PasskeyRefusal.NOT_ALLOWED, refused { tessera.signPasskey(created.id, null, request("other.com"), app.core()) })
        assertEquals(PasskeyRefusal.NOT_ALLOWED, refused { tessera.signPasskey(created.id, null, request("example.com", ByteArray(16)), app.core()) })
        assertEquals(PasskeyRefusal.SECURITY, refused { tessera.signPasskey(created.id, null, request(), Caller("https://evil.test", null, null).core()) })
        assertEquals(PasskeyRefusal.SECURITY, refused { tessera.signPasskey(created.id, null, request(), Caller("https://notexample.com", null, null).core()) })
    }

    @Test
    fun registrationRefusesExcludedUnsupportedAndForeignRequests() {
        val created = tessera.createPasskey(creation(), app.core())
        val credentialId = Base64Url.decode(JSONObject(created.json).getString("id"))
        assertEquals(PasskeyRefusal.INVALID_STATE, refused { tessera.createPasskey(creation(credentialId), app.core()) })
        assertEquals(PasskeyRefusal.NOT_SUPPORTED, refused { tessera.createPasskey(creation(algorithms = listOf(-8, -257)), app.core()) })
        assertEquals(PasskeyRefusal.SECURITY, refused { tessera.createPasskey(creation(), Caller("https://evil.test", null, null).core()) })
        assertEquals(PasskeyRefusal.DATA, refused { tessera.createPasskey("not json", app.core()) })
        assertEquals("nothing refused was saved", 1, tessera.entries().size)
    }

    @Test
    fun aPasskeyThisPhoneSavedBeforeTheCoreSignedStillSignsIn() {
        val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
        val credentialId = byteArrayOf(4, 3, 2, 1)
        val id = tessera.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", "Example", false),
                FieldValue("passkey.rp", "example.com", false),
                FieldValue("passkey.id", Base64Url.encode(credentialId), false),
                FieldValue("passkey.user", user, false),
                FieldValue("passkey.name", "me@example.com", false),
                FieldValue("passkey.key", Base64Url.encode(pair.private.encoded), true),
            ),
            null,
        )
        val response = JSONObject(tessera.signPasskey(id, null, request("example.com", credentialId), app.core())).getJSONObject("response")
        val signed = Base64Url.decode(response.getString("authenticatorData")) + Passkeys.sha256(Base64Url.decode(response.getString("clientDataJSON")))
        assertTrue("the key this phone's own crypto wrote is read by the core", verify(pair.public.encoded, signed, Base64Url.decode(response.getString("signature"))))
    }

    @Test
    fun appsAreKnownByTheirSigningKeyAndOnlyTrustedBrowsersNameAnOrigin() {
        val signing = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo!!
        val caller = Passkeys.caller(context, CallingAppInfo(context.packageName, signing), Passkeys.sha256("forged".toByteArray()))
        val expected = "android:apk-key-hash:" + Base64Url.encode(Passkeys.sha256(signing.apkContentsSigners.first().toByteArray()))
        assertEquals(expected, caller.origin)
        assertEquals(context.packageName, caller.packageName)
        assertNull("an app cannot bring its own client data", caller.clientDataHash)
        val pretender = CallingAppInfo(context.packageName, signing, "https://example.com")
        assertEquals(PasskeyRefusal.SECURITY, refused { Passkeys.caller(context, pretender, null) })
    }
}
