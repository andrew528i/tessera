package dev.panzer.tessera.credentials

import dev.panzer.tessera.ui.PASSKEY_ID
import dev.panzer.tessera.ui.PASSKEY_KEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.PASSKEY_USER
import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.net.URI
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import uniffi.tessera.FieldValue

class WebAuthnException(val reason: Reason, message: String) : Exception(message) {
    enum class Reason { NotAllowed, InvalidState, NotSupported, Security, Data }
}

class Passkey(val rpId: String, val credentialId: ByteArray, val userHandle: ByteArray, val userName: String, val privateKey: ByteArray) {
    fun fields(): List<FieldValue> = listOf(
        FieldValue(PASSKEY_RP, rpId, false),
        FieldValue(PASSKEY_ID, Base64Url.encode(credentialId), false),
        FieldValue(PASSKEY_USER, Base64Url.encode(userHandle), false),
        FieldValue(PASSKEY_NAME, userName, false),
        FieldValue(PASSKEY_KEY, Base64Url.encode(privateKey), true),
    )

    companion object {
        fun from(values: Map<String, String?>): Passkey? {
            val rp = values[PASSKEY_RP]?.takeIf { it.isNotEmpty() } ?: return null
            val credentialId = values[PASSKEY_ID] ?: return null
            val userHandle = values[PASSKEY_USER] ?: return null
            val privateKey = values[PASSKEY_KEY] ?: return null
            return runCatching {
                Passkey(
                    rpId = rp,
                    credentialId = Base64Url.decode(credentialId),
                    userHandle = Base64Url.decode(userHandle),
                    userName = values[PASSKEY_NAME].orEmpty(),
                    privateKey = Base64Url.decode(privateKey),
                )
            }.getOrNull()
        }
    }
}

class Caller(val origin: String, val packageName: String?, val clientDataHash: ByteArray?)

object Base64Url {
    fun encode(bytes: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    fun decode(text: String): ByteArray = Base64.getUrlDecoder().decode(text)
}

object WebAuthn {
    private const val ES256 = -7
    private const val USER_PRESENT = 0x01
    private const val USER_VERIFIED = 0x04
    private const val BACKUP_ELIGIBLE = 0x08
    private const val BACKED_UP = 0x10
    private const val ATTESTED = 0x40
    private const val SIGNED_FLAGS = USER_PRESENT or USER_VERIFIED or BACKUP_ELIGIBLE or BACKED_UP
    private const val ID_BYTES = 16
    private val random = SecureRandom()

    fun creationRpId(requestJson: String, origin: String?): String? =
        runCatching { JSONObject(requestJson).getJSONObject("rp").optString("id") }.getOrNull()?.ifEmpty { null } ?: origin?.let(::host)

    fun requestRpId(requestJson: String, origin: String?): String? =
        runCatching { JSONObject(requestJson).optString("rpId") }.getOrNull()?.ifEmpty { null } ?: origin?.let(::host)

    fun allowed(requestJson: String): List<ByteArray> = runCatching {
        ids(JSONObject(requestJson).optJSONArray("allowCredentials"))
    }.getOrDefault(emptyList())

    fun register(requestJson: String, caller: Caller, known: List<StoredPasskey>): Pair<Passkey, String> {
        val options = parse(requestJson)
        val rpId = creationRpId(requestJson, caller.origin) ?: throw WebAuthnException(WebAuthnException.Reason.Security, "The site did not say who it is")
        check(rpId, caller)
        val algorithms = options.optJSONArray("pubKeyCredParams") ?: JSONArray()
        if ((0 until algorithms.length()).none { algorithms.getJSONObject(it).optInt("alg") == ES256 }) {
            throw WebAuthnException(WebAuthnException.Reason.NotSupported, "The site asked for a key type Tessera does not make")
        }
        val user = options.optJSONObject("user") ?: throw WebAuthnException(WebAuthnException.Reason.Data, "The request has no user")
        val userHandle = decode(user.optString("id"))
        val userName = user.optString("name").ifEmpty { user.optString("displayName") }
        val excluded = ids(options.optJSONArray("excludeCredentials"))
        if (known.any { stored -> stored.rpId == rpId && excluded.any { it.contentEquals(stored.credentialId) } }) {
            throw WebAuthnException(WebAuthnException.Reason.InvalidState, "Tessera already keeps a passkey for this account")
        }
        val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1"), random) }.generateKeyPair()
        val public = pair.public as ECPublicKey
        val credentialId = ByteArray(ID_BYTES).also(random::nextBytes)
        val cose = Cbor.encode(
            linkedMapOf<Any, Any>(1 to 2, 3 to ES256, -1 to 1, -2 to coordinate(public.w.affineX), -3 to coordinate(public.w.affineY)),
        )
        val authenticatorData = ByteArrayOutputStream().apply {
            write(sha256(rpId.toByteArray()))
            write(SIGNED_FLAGS or ATTESTED)
            write(ByteArray(4))
            write(ByteArray(16))
            write(credentialId.size shr 8)
            write(credentialId.size and 0xff)
            write(credentialId)
            write(cose)
        }.toByteArray()
        val attestation = Cbor.encode(linkedMapOf<Any, Any>("fmt" to "none", "attStmt" to linkedMapOf<Any, Any>(), "authData" to authenticatorData))
        val response = JSONObject()
            .put("attestationObject", Base64Url.encode(attestation))
            .put("authenticatorData", Base64Url.encode(authenticatorData))
            .put("transports", JSONArray(listOf("internal", "hybrid")))
            .put("publicKeyAlgorithm", ES256)
            .put("publicKey", Base64Url.encode(public.encoded))
        clientData(caller, "webauthn.create", options)?.let { response.put("clientDataJSON", Base64Url.encode(it)) }
        val passkey = Passkey(rpId, credentialId, userHandle, userName, pair.private.encoded)
        return passkey to credential(credentialId, response).put("clientExtensionResults", JSONObject().put("credProps", JSONObject().put("rk", true))).toString()
    }

    fun authenticate(requestJson: String, caller: Caller, passkey: Passkey): String {
        val options = parse(requestJson)
        val rpId = requestRpId(requestJson, caller.origin) ?: throw WebAuthnException(WebAuthnException.Reason.Security, "The site did not say who it is")
        check(rpId, caller)
        val allowed = ids(options.optJSONArray("allowCredentials"))
        if (rpId != passkey.rpId || allowed.isNotEmpty() && allowed.none { it.contentEquals(passkey.credentialId) }) {
            throw WebAuthnException(WebAuthnException.Reason.NotAllowed, "This passkey belongs to another site")
        }
        val authenticatorData = sha256(rpId.toByteArray()) + byteArrayOf(SIGNED_FLAGS.toByte(), 0, 0, 0, 0)
        val data = clientData(caller, "webauthn.get", options)
        val hash = data?.let(::sha256) ?: caller.clientDataHash ?: throw WebAuthnException(WebAuthnException.Reason.Data, "The caller carried neither client data nor a hash")
        val key = KeyFactory.getInstance("EC").generatePrivate(PKCS8EncodedKeySpec(passkey.privateKey))
        val signature = Signature.getInstance("SHA256withECDSA").apply {
            initSign(key)
            update(authenticatorData)
            update(hash)
        }.sign()
        val response = JSONObject()
            .put("authenticatorData", Base64Url.encode(authenticatorData))
            .put("signature", Base64Url.encode(signature))
            .put("userHandle", Base64Url.encode(passkey.userHandle))
        data?.let { response.put("clientDataJSON", Base64Url.encode(it)) }
        return credential(passkey.credentialId, response).put("clientExtensionResults", JSONObject()).toString()
    }

    private fun credential(id: ByteArray, response: JSONObject): JSONObject = JSONObject()
        .put("id", Base64Url.encode(id))
        .put("rawId", Base64Url.encode(id))
        .put("type", "public-key")
        .put("authenticatorAttachment", "platform")
        .put("response", response)

    private fun clientData(caller: Caller, type: String, options: JSONObject): ByteArray? {
        if (caller.clientDataHash != null) return null
        val challenge = options.optString("challenge").ifEmpty { throw WebAuthnException(WebAuthnException.Reason.Data, "The request has no challenge") }
        val data = JSONObject().put("type", type).put("challenge", challenge).put("origin", caller.origin).put("crossOrigin", false)
        caller.packageName?.let { data.put("androidPackageName", it) }
        return data.toString().toByteArray()
    }

    private fun check(rpId: String, caller: Caller) {
        val host = host(caller.origin) ?: return
        if (host != rpId && !host.endsWith(".$rpId")) {
            throw WebAuthnException(WebAuthnException.Reason.Security, "$host cannot use passkeys of $rpId")
        }
    }

    private fun host(origin: String): String? =
        origin.takeIf { it.startsWith("https://") }?.let { runCatching { URI(it).host?.lowercase() }.getOrNull() }

    private fun parse(requestJson: String): JSONObject = runCatching { JSONObject(requestJson) }
        .getOrElse { throw WebAuthnException(WebAuthnException.Reason.Data, "The request is not valid JSON") }

    private fun ids(array: JSONArray?): List<ByteArray> {
        if (array == null) return emptyList()
        return (0 until array.length()).mapNotNull { index -> array.optJSONObject(index)?.optString("id")?.takeIf { it.isNotEmpty() }?.let(::decode) }
    }

    private fun decode(text: String): ByteArray = runCatching { Base64Url.decode(text) }
        .getOrElse { throw WebAuthnException(WebAuthnException.Reason.Data, "The request has a malformed identifier") }

    private fun coordinate(value: BigInteger): ByteArray {
        val bytes = value.toByteArray().dropWhile { it == 0.toByte() }.toByteArray()
        return ByteArray(32 - bytes.size) + bytes
    }

    fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)
}

object Cbor {
    fun encode(value: Any): ByteArray = ByteArrayOutputStream().also { write(it, value) }.toByteArray()

    private fun write(out: ByteArrayOutputStream, value: Any) {
        when (value) {
            is Int -> if (value >= 0) head(out, 0, value.toLong()) else head(out, 1, -1L - value)
            is ByteArray -> {
                head(out, 2, value.size.toLong())
                out.write(value)
            }
            is String -> {
                val bytes = value.toByteArray()
                head(out, 3, bytes.size.toLong())
                out.write(bytes)
            }
            is Map<*, *> -> {
                head(out, 5, value.size.toLong())
                value.forEach { (key, item) ->
                    write(out, key!!)
                    write(out, item!!)
                }
            }
            else -> throw IllegalArgumentException("CBOR cannot encode ${value::class.simpleName}")
        }
    }

    private fun head(out: ByteArrayOutputStream, major: Int, length: Long) {
        val type = major shl 5
        when {
            length < 24 -> out.write(type or length.toInt())
            length < 0x100 -> {
                out.write(type or 24)
                out.write(length.toInt())
            }
            length < 0x10000 -> {
                out.write(type or 25)
                out.write((length shr 8).toInt())
                out.write((length and 0xff).toInt())
            }
            else -> {
                out.write(type or 26)
                for (shift in 24 downTo 0 step 8) out.write(((length shr shift) and 0xff).toInt())
            }
        }
    }
}
