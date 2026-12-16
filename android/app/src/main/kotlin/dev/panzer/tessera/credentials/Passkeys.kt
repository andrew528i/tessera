package dev.panzer.tessera.credentials

import android.content.Context
import androidx.core.net.toUri
import androidx.credentials.provider.CallingAppInfo
import dev.panzer.tessera.autofill.Browsers
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Vault
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import uniffi.tessera.Entry
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.TesseraException

class StoredPasskey(val entryId: String, val title: String, val rpId: String, val credentialId: ByteArray, val userName: String)

object Passkeys {
    fun caller(context: Context, info: CallingAppInfo, clientDataHash: ByteArray?): Caller {
        if (!info.isOriginPopulated()) {
            val signer = info.signingInfo.apkContentsSigners.firstOrNull()
                ?: throw WebAuthnException(WebAuthnException.Reason.Security, "${info.packageName} is not signed")
            return Caller("android:apk-key-hash:" + Base64Url.encode(WebAuthn.sha256(signer.toByteArray())), info.packageName, null)
        }
        val origin = runCatching { info.getOrigin(Browsers.allowlist(context)) }.getOrNull()
            ?: throw WebAuthnException(WebAuthnException.Reason.Security, "${info.packageName} is not a browser Tessera trusts")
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

    suspend fun save(vault: Vault, passkey: Passkey): String {
        val target = Target(passkey.rpId, null)
        val holders = stored(vault.entries.value).map { it.entryId }.toSet()
        val login = Matcher.rank(vault.entries.value.filter { it.kind == Kind.LOGIN }, target)
            .firstOrNull { it.id !in holders && (it.username ?: "").equals(passkey.userName, ignoreCase = true) }
        if (login != null) {
            vault.update(login.id, passkey.fields(), login.groupId)
            return login.title
        }
        val title = Matcher.title(target)
        suspend fun create(named: String): String {
            vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue(TITLE, named, false),
                    FieldValue(USERNAME, passkey.userName.ifEmpty { null }, false),
                    FieldValue(URLS, Matcher.url(target), false),
                ) + passkey.fields(),
                null,
            )
            return named
        }
        return try {
            create(title)
        } catch (clash: TesseraException.Duplicate) {
            val existing = vault.entries.value.firstOrNull { it.id == clash.id }
            if (existing != null && Matcher.sameSite(existing, target)) {
                vault.update(existing.id, passkey.fields(), existing.groupId)
                existing.title
            } else {
                create("$title (${passkey.rpId})")
            }
        }
    }
}
