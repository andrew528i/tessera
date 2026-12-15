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
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.Vault
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class TesseraCredentialService : CredentialProviderService() {
    private val scope = MainScope()

    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) {
        val vault = TesseraApplication.of(this).vault
        val supported = request.beginGetCredentialOptions.any { it is BeginGetPasswordOption || it is BeginGetPublicKeyCredentialOption }
        when {
            !supported || vault.stage.value == Stage.Unpaired -> callback.onResult(BeginGetCredentialResponse())
            vault.stage.value != Stage.Unlocked -> callback.onResult(
                BeginGetCredentialResponse(authenticationActions = listOf(AuthenticationAction(getString(R.string.credentials_unlock), CredentialActivity.unlocking(this)))),
            )
            else -> {
                val job = scope.launch {
                    runCatching { credentials(this@TesseraCredentialService, request) }
                        .onSuccess(callback::onResult)
                        .onFailure { callback.onError(GetCredentialUnknownException(it.message)) }
                }
                cancellationSignal.setOnCancelListener { job.cancel() }
            }
        }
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
            request is BeginCreatePublicKeyCredentialRequest ->
                BeginCreateCredentialResponse(createEntries = listOf(CreateEntry.Builder(ACCOUNT, CredentialActivity.savingPasskey(this)).build()))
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

        suspend fun credentials(context: Context, request: BeginGetCredentialRequest): BeginGetCredentialResponse {
            val vault = TesseraApplication.of(context).vault
            val info = request.callingAppInfo
            val passwords = request.beginGetCredentialOptions.filterIsInstance<BeginGetPasswordOption>()
            val matches = if (passwords.isEmpty()) emptyList() else Matcher.rank(vault.entries.value, Passkeys.target(context, info)).take(MAX_ENTRIES)
            val entries: List<CredentialEntry> = passwords.flatMap { option ->
                matches.map { entry ->
                    PasswordCredentialEntry.Builder(context, entry.username ?: entry.title, CredentialActivity.getting(context, entry.id), option)
                        .setDisplayName(entry.title)
                        .build()
                }
            } + request.beginGetCredentialOptions.filterIsInstance<BeginGetPublicKeyCredentialOption>().flatMap { option ->
                passkeys(context, vault, info, option)
            }
            return BeginGetCredentialResponse(credentialEntries = entries)
        }

        private suspend fun passkeys(context: Context, vault: Vault, info: CallingAppInfo?, option: BeginGetPublicKeyCredentialOption): List<CredentialEntry> {
            val origin = info?.let { runCatching { Passkeys.caller(context, it, null).origin }.getOrNull() } ?: return emptyList()
            val rpId = WebAuthn.requestRpId(option.requestJson, origin) ?: return emptyList()
            val allowed = WebAuthn.allowed(option.requestJson)
            return Passkeys.stored(vault, rpId)
                .filter { stored -> allowed.isEmpty() || allowed.any { it.contentEquals(stored.passkey.credentialId) } }
                .take(MAX_ENTRIES)
                .map { stored ->
                    PublicKeyCredentialEntry.Builder(context, stored.passkey.userName.ifEmpty { stored.title }, CredentialActivity.signingIn(context, stored.entryId), option)
                        .setDisplayName(stored.title)
                        .build()
                }
        }
    }
}
