package dev.panzer.tessera.credentials

import android.content.Context
import android.os.Build
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.provider.BeginCreateCredentialRequest
import androidx.credentials.provider.BeginCreateCredentialResponse
import androidx.credentials.provider.BeginCreatePasswordCredentialRequest
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.provider.BeginCreatePublicKeyCredentialRequest
import androidx.credentials.provider.BeginGetPasswordOption
import androidx.credentials.provider.BeginGetPublicKeyCredentialOption
import androidx.credentials.provider.CallingAppInfo
import androidx.credentials.provider.CredentialEntry
import androidx.credentials.provider.PublicKeyCredentialEntry
import androidx.credentials.provider.CreateEntry
import androidx.credentials.provider.CredentialProviderService
import androidx.credentials.provider.PasswordCredentialEntry
import androidx.credentials.provider.ProviderClearCredentialStateRequest
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.Instant
import uniffi.tessera.Entry
import uniffi.tessera.passkeyAllowed
import uniffi.tessera.passkeyRequestRpId

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class TesseraCredentialService : CredentialProviderService() {
    private val scope = MainScope()

    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) {
        val app = TesseraApplication.of(this)
        val supported = request.beginGetCredentialOptions.any { it is BeginGetPasswordOption || it is BeginGetPublicKeyCredentialOption }
        if (!supported || app.vault.stage.value == Stage.Unpaired) {
            callback.onResult(BeginGetCredentialResponse())
            return
        }
        val job = scope.launch {
            runCatching {
                val target = Passkeys.target(this@TesseraCredentialService, request.callingAppInfo)
                val unlocked = app.vault.isUnlockedFor(target)
                val entries = if (unlocked) app.vault.entries.value else withContext(Dispatchers.IO) { app.index.load() + app.locked.entries() }
                // A locked vault answers with ordinary credential entries, never an AuthenticationAction:
                // Credential Manager shows the unlock action as its own sheet as soon as the app asks,
                // before the user touches anything. Locked entries ask for the master password only
                // when one of them is picked.
                credentials(this@TesseraCredentialService, request, entries, unlocked)
            }
                .onSuccess(callback::onResult)
                .onFailure {
                    Diagnostics.log("passkey", "could not answer a sign-in request", it)
                    callback.onError(GetCredentialUnknownException(it.message))
                }
        }
        cancellationSignal.setOnCancelListener { job.cancel() }
    }

    override fun onBeginCreateCredentialRequest(
        request: BeginCreateCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginCreateCredentialResponse, CreateCredentialException>,
    ) {
        val vault = TesseraApplication.of(this).vault
        val response = when {
            vault.stage.value == Stage.Unpaired -> BeginCreateCredentialResponse()
            request is BeginCreatePasswordCredentialRequest ->
                BeginCreateCredentialResponse(createEntries = listOf(CreateEntry.Builder(ACCOUNT, CredentialActivity.saving(this)).build()))
            request is BeginCreatePublicKeyCredentialRequest -> {
                Diagnostics.log("passkey", "${caller(this, request.callingAppInfo)} offered to save a new passkey in Tessera")
                BeginCreateCredentialResponse(createEntries = listOf(CreateEntry.Builder(ACCOUNT, CredentialActivity.savingPasskey(this)).build()))
            }
            else -> BeginCreateCredentialResponse()
        }
        callback.onResult(response)
    }

    override fun onClearCredentialStateRequest(
        request: ProviderClearCredentialStateRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<Void?, ClearCredentialException>,
    ) {
        callback.onResult(null)
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val ACCOUNT = "Tessera"
        private const val MAX_ENTRIES = 8

        fun credentials(context: Context, request: BeginGetCredentialRequest, entries: List<Entry>, unlocked: Boolean): BeginGetCredentialResponse {
            val info = request.callingAppInfo
            val passwords = request.beginGetCredentialOptions.filterIsInstance<BeginGetPasswordOption>()
            val options = request.beginGetCredentialOptions.filterIsInstance<BeginGetPublicKeyCredentialOption>()
            val matches = if (passwords.isEmpty()) emptyList() else Matcher.rank(entries, Passkeys.target(context, info)).take(MAX_ENTRIES)
            val logins: List<CredentialEntry> = passwords.flatMap { option ->
                matches.map { entry ->
                    PasswordCredentialEntry.Builder(context, entry.username ?: entry.title, CredentialActivity.getting(context, entry.id), option)
                        .setDisplayName(entry.title)
                        .build()
                }
            }
            val passkeys = options.map { option -> passkeys(context, entries, info, option, unlocked) }
            val keys = passkeys.flatMap { it.entries }
            val lines = buildList {
                if (passwords.isNotEmpty()) add("${caller(context, info)} asked for a password, offered ${matches.size}${if (unlocked) "" else " while locked"}")
                passkeys.mapNotNullTo(this) { it.line }
            }
            if (lines.isNotEmpty()) Diagnostics.log("credentials", lines.joinToString("; "))
            return BeginGetCredentialResponse(credentialEntries = logins + keys)
        }

        private class Offered(val entries: List<CredentialEntry>, val line: String)

        private fun passkeys(context: Context, entries: List<Entry>, info: CallingAppInfo?, option: BeginGetPublicKeyCredentialOption, unlocked: Boolean): Offered {
            val passkeyCaller = info?.let { runCatching { Passkeys.caller(context, it, null) }.getOrNull() }
            val origin = passkeyCaller?.origin
            val rpId = passkeyCaller?.let { passkeyRequestRpId(option.requestJson, it.core()) }
            if (origin == null || rpId == null) {
                return Offered(emptyList(), "${caller(context, info)} asked for a passkey, offered none: ${if (origin == null) "the caller is not trusted" else "the site does not match the page"}")
            }
            val allowed = passkeyAllowed(option.requestJson)
            val stored = Passkeys.stored(entries, rpId)
            val offered = stored
                .filter { it.offered(allowed) }
                .take(MAX_ENTRIES)
            val line = "$origin asked for a passkey for $rpId, offered ${offered.size} of ${stored.size} kept" +
                (if (allowed.isEmpty()) "" else ", the site named ${allowed.size}") + (if (unlocked) "" else " while locked")
            return Offered(
                Passkeys.labelled(context, offered).map { (stored, hint) ->
                    val account = listOfNotNull(stored.userName.ifEmpty { null }, hint).joinToString(" · ")
                    PublicKeyCredentialEntry.Builder(context, stored.title.ifEmpty { stored.rpId }, CredentialActivity.signingIn(context, stored.entryId, stored.credential), option)
                        .setDisplayName(account.ifEmpty { null })
                        .apply { if (stored.used > 0) setLastUsedTime(Instant.ofEpochMilli(stored.used)) }
                        .build()
                },
                line,
            )
        }

        fun caller(context: Context, info: CallingAppInfo?): String {
            if (info == null) return "an unknown app"
            val target = Passkeys.target(context, info)
            return target.domain ?: info.packageName
        }
    }
}
