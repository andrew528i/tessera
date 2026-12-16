package dev.panzer.tessera

import android.content.pm.PackageManager
import androidx.credentials.provider.CallingAppInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Caller
import dev.panzer.tessera.credentials.Passkey
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.credentials.StoredPasskey
import dev.panzer.tessera.credentials.WebAuthn
import dev.panzer.tessera.credentials.WebAuthnException
import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.security.KeyFactory
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.X509EncodedKeySpec
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class WebAuthnTest {
    private val app = Caller("android:apk-key-hash:abc", "com.example.shop", null)
    private val user = Base64Url.encode("user-1".toByteArray())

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

    @Test
    fun registrationCarriesAnUncheckedNoneAttestationWithACoseKey() {
        val (passkey, json) = WebAuthn.register(creation(), app, emptyList())
        val credential = JSONObject(json)
        val response = credential.getJSONObject("response")
        assertEquals(Base64Url.encode(passkey.credentialId), credential.getString("id"))
        assertEquals(credential.getString("id"), credential.getString("rawId"))
        assertEquals("platform", credential.getString("authenticatorAttachment"))
        assertTrue(credential.getJSONObject("clientExtensionResults").getJSONObject("credProps").getBoolean("rk"))
        assertEquals(-7, response.getInt("publicKeyAlgorithm"))
        assertArrayEquals("user-1".toByteArray(), passkey.userHandle)
        assertEquals("me@example.com", passkey.userName)

        val client = JSONObject(String(Base64Url.decode(response.getString("clientDataJSON"))))
        assertEquals("webauthn.create", client.getString("type"))
        assertEquals("Y2hhbGxlbmdl", client.getString("challenge"))
        assertEquals("android:apk-key-hash:abc", client.getString("origin"))
        assertEquals("com.example.shop", client.getString("androidPackageName"))

        val public = KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(Base64Url.decode(response.getString("publicKey")))) as ECPublicKey
        val cose = byteArrayOf(0xA5.toByte(), 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20) + coordinate(public.w.affineX) +
            byteArrayOf(0x22, 0x58, 0x20) + coordinate(public.w.affineY)
        val authenticatorData = WebAuthn.sha256("example.com".toByteArray()) + byteArrayOf(0x5D, 0, 0, 0, 0) + ByteArray(16) +
            byteArrayOf(0, 16) + passkey.credentialId + cose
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
        val (passkey, created) = WebAuthn.register(creation(), app, emptyList())
        val publicKey = Base64Url.decode(JSONObject(created).getJSONObject("response").getString("publicKey"))
        val response = JSONObject(WebAuthn.authenticate(request("example.com", passkey.credentialId), app, passkey)).getJSONObject("response")
        val data = Base64Url.decode(response.getString("authenticatorData"))
        val client = Base64Url.decode(response.getString("clientDataJSON"))
        assertArrayEquals(WebAuthn.sha256("example.com".toByteArray()) + byteArrayOf(0x1D, 0, 0, 0, 0), data)
        assertEquals("webauthn.get", JSONObject(String(client)).getString("type"))
        assertArrayEquals("user-1".toByteArray(), Base64Url.decode(response.getString("userHandle")))
        assertTrue(verify(publicKey, data + WebAuthn.sha256(client), Base64Url.decode(response.getString("signature"))))

        val browser = Caller("https://login.example.com", null, WebAuthn.sha256("browser client data".toByteArray()))
        val signed = JSONObject(WebAuthn.authenticate(request(), browser, passkey)).getJSONObject("response")
        assertFalse(signed.has("clientDataJSON"))
        assertTrue(
            verify(publicKey, Base64Url.decode(signed.getString("authenticatorData")) + browser.clientDataHash!!, Base64Url.decode(signed.getString("signature"))),
        )

        fun refused(block: () -> Unit) = assertThrows(WebAuthnException::class.java, block).reason
        assertEquals(WebAuthnException.Reason.NotAllowed, refused { WebAuthn.authenticate(request("other.com"), app, passkey) })
        assertEquals(WebAuthnException.Reason.NotAllowed, refused { WebAuthn.authenticate(request("example.com", ByteArray(16)), app, passkey) })
        assertEquals(WebAuthnException.Reason.Security, refused { WebAuthn.authenticate(request(), Caller("https://evil.test", null, null), passkey) })
        assertEquals(WebAuthnException.Reason.Security, refused { WebAuthn.authenticate(request(), Caller("https://notexample.com", null, null), passkey) })
    }

    @Test
    fun registrationRefusesExcludedUnsupportedAndForeignRequests() {
        val (passkey, _) = WebAuthn.register(creation(), app, emptyList())
        fun refused(block: () -> Unit) = assertThrows(WebAuthnException::class.java, block).reason
        assertEquals(WebAuthnException.Reason.InvalidState, refused { WebAuthn.register(creation(passkey.credentialId), app, listOf(StoredPasskey("1", "Example", passkey.rpId, passkey.credentialId, passkey.userName))) })
        assertEquals(WebAuthnException.Reason.NotSupported, refused { WebAuthn.register(creation(algorithms = listOf(-8, -257)), app, emptyList()) })
        assertEquals(WebAuthnException.Reason.Security, refused { WebAuthn.register(creation(), Caller("https://evil.test", null, null), emptyList()) })
        assertEquals(WebAuthnException.Reason.Data, refused { WebAuthn.register("not json", app, emptyList()) })
    }

    @Test
    fun passkeysSurviveTheirFields() {
        val (passkey, _) = WebAuthn.register(creation(), app, emptyList())
        val restored = Passkey.from(passkey.fields().associate { it.name to it.value })!!
        assertEquals(passkey.rpId, restored.rpId)
        assertArrayEquals(passkey.credentialId, restored.credentialId)
        assertArrayEquals(passkey.userHandle, restored.userHandle)
        assertArrayEquals(passkey.privateKey, restored.privateKey)
        assertTrue(passkey.fields().single { it.name == "passkey.key" }.protected)
        assertNull(Passkey.from(mapOf("username" to "me")))
    }

    @Test
    fun appsAreKnownByTheirSigningKeyAndOnlyTrustedBrowsersNameAnOrigin() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val signing = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo!!
        val caller = Passkeys.caller(context, CallingAppInfo(context.packageName, signing), WebAuthn.sha256("forged".toByteArray()))
        val expected = "android:apk-key-hash:" + Base64Url.encode(WebAuthn.sha256(signing.apkContentsSigners.first().toByteArray()))
        assertEquals(expected, caller.origin)
        assertEquals(context.packageName, caller.packageName)
        assertNull("an app cannot bring its own client data", caller.clientDataHash)
        val pretender = CallingAppInfo(context.packageName, signing, "https://example.com")
        assertEquals(
            WebAuthnException.Reason.Security,
            assertThrows(WebAuthnException::class.java) { Passkeys.caller(context, pretender, null) }.reason,
        )
    }
}
