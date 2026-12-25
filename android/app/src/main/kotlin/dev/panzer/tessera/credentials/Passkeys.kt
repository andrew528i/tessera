package dev.panzer.tessera.credentials

import android.content.Context
import android.text.format.DateUtils
import androidx.core.net.toUri
import androidx.credentials.provider.CallingAppInfo
import dev.panzer.tessera.R
import dev.panzer.tessera.autofill.Browsers
import dev.panzer.tessera.autofill.Target
import java.security.MessageDigest
import java.text.DateFormat
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.Base64
import java.util.Date
import uniffi.tessera.Entry
import uniffi.tessera.Kind
import uniffi.tessera.PasskeyCaller
import uniffi.tessera.PasskeyRefusal
import uniffi.tessera.TesseraException

class StoredPasskey(
    val entryId: String,
    val title: String,
    val rpId: String,
    val credentialId: ByteArray,
    val userName: String,
    val discoverable: Boolean = true,
    val added: Long = 0,
    val updated: Boolean = false,
    val label: String = "",
    val used: Long = 0,
) {
    val credential: String get() = Base64Url.encode(credentialId)

    fun offered(allowed: List<ByteArray>): Boolean = if (allowed.isEmpty()) discoverable else allowed.any { it.contentEquals(credentialId) }
}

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
        .flatMap { entry ->
            entry.passkeys.ifEmpty { listOfNotNull(entry.passkey) }.filter { rpId == null || it.rp == rpId }.mapNotNull { passkey ->
                val credentialId = runCatching { Base64Url.decode(passkey.credentialId) }.getOrNull() ?: return@mapNotNull null
                val used = (passkey.used ?: entry.used)?.toLong() ?: 0
                StoredPasskey(entry.id, entry.title, passkey.rp, credentialId, passkey.userName, passkey.discoverable, passkey.added.toLong(), passkey.updated, passkey.label, used)
            }
        }

    fun day(millis: Long): String = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(millis))

    private fun localDay(millis: Long): LocalDate = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()).toLocalDate()

    fun labelled(context: Context, shown: List<StoredPasskey>): List<Pair<StoredPasskey, String?>> =
        shown.groupBy { it.userName.lowercase() }.values.flatMap { group ->
            val signIn = group.filter { it.discoverable }
            group.map { passkey ->
                val twins = signIn.filter { !it.credentialId.contentEquals(passkey.credentialId) }
                val note = when {
                    !passkey.discoverable -> context.getString(R.string.item_passkey_second_step)
                    twins.isEmpty() || passkey.added <= 0 || passkey.label.isNotBlank() -> null
                    else -> {
                        val sameDay = twins.any { localDay(it.added) == localDay(passkey.added) }
                        val day = if (sameDay) DateUtils.formatDateTime(context, passkey.added, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH) else day(passkey.added)
                        context.getString(if (passkey.updated) R.string.item_passkey_updated else R.string.item_passkey_added, day)
                    }
                }
                passkey to listOfNotNull(passkey.label.trim().ifEmpty { null }, note).joinToString(" · ").ifEmpty { null }
            }
        }.sortedWith(compareByDescending<Pair<StoredPasskey, String?>> { it.first.used }.thenByDescending { it.first.added })

    fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)
}
