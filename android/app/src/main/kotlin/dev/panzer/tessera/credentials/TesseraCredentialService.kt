package dev.panzer.tessera.credentials

import android.content.Context
import android.os.Build
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.provider.AuthenticationAction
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
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.Entry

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
                val unlocked = app.vault.stage.value == Stage.Unlocked
                val entries = if (unlocked) app.vault.entries.value else withContext(Dispatchers.IO) { app.index.load() }
                val response = credentials(this@TesseraCredentialService, request, entries, unlocked)
                if (unlocked || response.credentialEntries.isNotEmpty()) response
                else BeginGetCredentialResponse(authenticationActions = listOf(AuthenticationAction(getString(R.string.credentials_unlock), CredentialActivity.unlocking(this@TesseraCredentialService))))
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
            val matches = if (passwords.isEmpty()) emptyList() else Matcher.rank(entries, Passkeys.target(context, info)).take(MAX_ENTRIES)
            val logins: List<CredentialEntry> = passwords.flatMap { option ->
                matches.map { entry ->
                    PasswordCredentialEntry.Builder(context, entry.username ?: entry.title, CredentialActivity.getting(context, entry.id), option)
                        .setDisplayName(entry.title)
                        .build()
                }
            }
            val keys = request.beginGetCredentialOptions.filterIsInstance<BeginGetPublicKeyCredentialOption>().flatMap { option ->
                passkeys(context, entries, info, option, unlocked)
            }
            if (passwords.isNotEmpty()) {
                Diagnostics.log("credentials", "${caller(context, info)} asked for a password, offered ${matches.size}${if (unlocked) "" else " while locked"}")
            }
            return BeginGetCredentialResponse(credentialEntries = logins + keys)
        }

        private fun passkeys(context: Context, entries: List<Entry>, info: CallingAppInfo?, option: BeginGetPublicKeyCredentialOption, unlocked: Boolean): List<CredentialEntry> {
            val origin = info?.let { runCatching { Passkeys.caller(context, it, null).origin }.getOrNull() }
            val rpId = origin?.let { WebAuthn.requestRpId(option.requestJson, it) }
            if (origin == null || rpId == null) {
                Diagnostics.log("passkey", "${caller(context, info)} asked for a passkey, offered none: ${if (origin == null) "the caller is not trusted" else "the site does not match the page"}")
                return emptyList()
            }
            val allowed = WebAuthn.allowed(option.requestJson)
            val stored = Passkeys.stored(entries, rpId)
            val offered = stored
                .filter { stored -> allowed.isEmpty() || allowed.any { it.contentEquals(stored.credentialId) } }
                .take(MAX_ENTRIES)
            Diagnostics.log(
                "passkey",
                "$origin asked for a passkey for $rpId, offered ${offered.size} of ${stored.size} kept" +
                    (if (allowed.isEmpty()) "" else ", the site named ${allowed.size}") + (if (unlocked) "" else " while locked"),
            )
            return offered.map { stored ->
                PublicKeyCredentialEntry.Builder(context, stored.userName.ifEmpty { stored.title }, CredentialActivity.signingIn(context, stored.entryId), option)
                    .setDisplayName(stored.title)
                    .build()
            }
        }

        fun caller(context: Context, info: CallingAppInfo?): String {
            if (info == null) return "an unknown app"
            val target = Passkeys.target(context, info)
            return target.domain ?: info.packageName
        }
    }
}
