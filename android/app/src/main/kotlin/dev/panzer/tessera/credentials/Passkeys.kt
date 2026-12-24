package dev.panzer.tessera.credentials

import android.content.Context
import androidx.core.net.toUri
import androidx.credentials.provider.CallingAppInfo
import dev.panzer.tessera.autofill.Browsers
import dev.panzer.tessera.autofill.Target
import java.security.MessageDigest
import java.util.Base64
import uniffi.tessera.Entry
import uniffi.tessera.Kind
import uniffi.tessera.PasskeyCaller
import uniffi.tessera.PasskeyRefusal
import uniffi.tessera.TesseraException

class StoredPasskey(val entryId: String, val title: String, val rpId: String, val credentialId: ByteArray, val userName: String)

class Caller(val origin: String, val packageName: String?, val clientDataHash: ByteArray?) {
    fun core(): PasskeyCaller = PasskeyCaller(origin, packageName, clientDataHash)
}

object Base64Url {
    fun encode(bytes: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    fun decode(text: String): ByteArray = Base64.getUrlDecoder().decode(text)
}

object Passkeys {
    fun caller(context: Context, info: CallingAppInfo, clientDataHash: ByteArray?): Caller {
        if (!info.isOriginPopulated()) {
            val signer = info.signingInfo.apkContentsSigners.firstOrNull()
                ?: throw TesseraException.Refused(PasskeyRefusal.SECURITY, "${info.packageName} is not signed")
            return Caller("android:apk-key-hash:" + Base64Url.encode(sha256(signer.toByteArray())), info.packageName, null)
        }
        val origin = runCatching { info.getOrigin(Browsers.allowlist(context)) }.getOrNull()
            ?: throw TesseraException.Refused(PasskeyRefusal.SECURITY, "${info.packageName} is not a browser Tessera trusts")
        return Caller(origin.trimEnd('/'), null, clientDataHash)
    }

    fun target(context: Context, info: CallingAppInfo?): Target {
        if (info == null) return Target(null, null)
        val origin = if (info.isOriginPopulated()) runCatching { info.getOrigin(Browsers.allowlist(context)) }.getOrNull() else null
        val host = origin?.let { it.toUri().host }
        return if (host != null) Target(host, info.packageName) else Target(null, info.packageName)
    }

    fun stored(entries: List<Entry>, rpId: String? = null): List<StoredPasskey> = entries
        .filter { it.kind == Kind.LOGIN && it.trashed == null }
        .mapNotNull { entry ->
            val passkey = entry.passkey?.takeIf { rpId == null || it.rp == rpId } ?: return@mapNotNull null
            val credentialId = runCatching { Base64Url.decode(passkey.credentialId) }.getOrNull() ?: return@mapNotNull null
            StoredPasskey(entry.id, entry.title, passkey.rp, credentialId, passkey.userName)
        }

    fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)
}
