package dev.panzer.tessera.credentials

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.annotation.RequiresApi
import androidx.credentials.CreatePasswordRequest
import androidx.credentials.CreatePasswordResponse
import androidx.credentials.GetCredentialResponse
import androidx.credentials.PasswordCredential
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.domerrors.DataError
import androidx.credentials.exceptions.domerrors.DomError
import androidx.credentials.exceptions.domerrors.InvalidStateError
import androidx.credentials.exceptions.domerrors.NotAllowedError
import androidx.credentials.exceptions.domerrors.NotSupportedError
import androidx.credentials.exceptions.domerrors.SecurityError
import androidx.credentials.exceptions.publickeycredential.CreatePublicKeyCredentialDomException
import androidx.credentials.exceptions.publickeycredential.GetPublicKeyCredentialDomException
import androidx.credentials.provider.PendingIntentHandler
import androidx.lifecycle.lifecycleScope
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.SheetActivity
import dev.panzer.tessera.ui.USERNAME
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.TesseraException

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class CredentialActivity : SheetActivity() {
    enum class Mode { Unlock, Get, Save, Passkey, SavePasskey }

    private lateinit var mode: Mode

    override val heading: String
        get() = when (mode) {
            Mode.Save -> getString(R.string.credentials_save)
            Mode.SavePasskey -> getString(R.string.credentials_save_passkey)
            Mode.Unlock, Mode.Get, Mode.Passkey -> getString(R.string.credentials_sign_in)
        }

    override val verifies: Boolean get() = mode == Mode.Passkey || mode == Mode.SavePasskey

    override fun onCreate(savedInstanceState: Bundle?) {
        mode = Mode.valueOf(intent.getStringExtra(MODE) ?: Mode.Unlock.name)
        super.onCreate(savedInstanceState)
    }

    override fun fillTarget(): Target? = runCatching {
        val info = when (mode) {
            Mode.Unlock -> PendingIntentHandler.retrieveBeginGetCredentialRequest(intent)?.callingAppInfo
            Mode.Get, Mode.Passkey -> PendingIntentHandler.retrieveProviderGetCredentialRequest(intent)?.callingAppInfo
            Mode.Save, Mode.SavePasskey -> PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent)?.callingAppInfo
        }
        info?.let { Passkeys.target(this, it) }
    }.getOrNull()

    override fun proceed() {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching {
                when (mode) {
                    Mode.Unlock -> unlocked()
                    Mode.Get -> got()
                    Mode.Save -> saved()
                    Mode.Passkey -> signedIn()
                    Mode.SavePasskey -> savedPasskey()
                }
            }.onSuccess { result ->
                if (result != null) setResult(RESULT_OK, result)
            }.onFailure {
                Diagnostics.log("credentials", "the ${mode.name} sheet failed", it)
                Toast.makeText(this@CredentialActivity, describe(this@CredentialActivity, it), Toast.LENGTH_LONG).show()
            }
            finish()
        }
    }

    private suspend fun unlocked(): Intent? {
        val request = PendingIntentHandler.retrieveBeginGetCredentialRequest(intent) ?: return null
        val response = TesseraCredentialService.credentials(this, request, TesseraApplication.of(this).vault.entries.value, unlocked = true)
        return Intent().also { PendingIntentHandler.setBeginGetCredentialResponse(it, response) }
    }

    private suspend fun got(): Intent? {
        PendingIntentHandler.retrieveProviderGetCredentialRequest(intent) ?: return null
        val id = intent.getStringExtra(ENTRY) ?: return null
        val app = TesseraApplication.of(this)
        val item = runCatching { app.vault.item(id) }.getOrNull() ?: run {
            val resolved = withContext(Dispatchers.IO) { app.locked.resolved(id) } ?: throw TesseraException.NotFound()
            app.vault.item(resolved)
        }
        val fields = item.fields.associate { it.name to it.value }
        val password = fields[PASSWORD] ?: throw IllegalStateException(getString(R.string.credentials_no_password))
        val credential = PasswordCredential(fields[USERNAME].orEmpty(), password)
        app.vault.markUsed(item.entry.id)
        app.vault.touchSession(fillTarget())
        return Intent().also { PendingIntentHandler.setGetCredentialResponse(it, GetCredentialResponse(credential)) }
    }

    private suspend fun saved(): Intent? {
        val request = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent) ?: return null
        val created = request.callingRequest as? CreatePasswordRequest ?: return null
        val target = Passkeys.target(this, request.callingAppInfo)
        val message = TesseraAutofillService.save(this, target, created.id, created.password)
        TesseraApplication.of(this).vault.touchSession(target)
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
        return Intent().also { PendingIntentHandler.setCreateCredentialResponse(it, CreatePasswordResponse()) }
    }

    private suspend fun signedIn(): Intent? {
        val request = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent) ?: return null
        val option = request.credentialOptions.filterIsInstance<GetPublicKeyCredentialOption>().firstOrNull() ?: return null
        val id = intent.getStringExtra(ENTRY) ?: return null
        return try {
            val caller = Passkeys.caller(this, request.callingAppInfo, option.clientDataHash)
            val passkey = Passkey.from(TesseraApplication.of(this).vault.item(id).fields.associate { it.name to it.value })
                ?: throw WebAuthnException(WebAuthnException.Reason.NotAllowed, "This login has no passkey")
            val json = WebAuthn.authenticate(option.requestJson, caller, passkey)
            TesseraApplication.of(this).vault.markUsed(id)
            TesseraApplication.of(this).vault.touchSession(fillTarget())
            Diagnostics.log("passkey", "signed in to ${passkey.rpId} for ${caller.origin}")
            Intent().also { PendingIntentHandler.setGetCredentialResponse(it, GetCredentialResponse(PublicKeyCredential(json))) }
        } catch (refused: WebAuthnException) {
            Diagnostics.log("passkey", "refused a sign-in: ${refused.message}")
            Intent().also { PendingIntentHandler.setGetCredentialException(it, GetPublicKeyCredentialDomException(domError(refused), refused.message)) }
        }
    }

    private suspend fun savedPasskey(): Intent? {
        val request = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent) ?: return null
        val created = request.callingRequest as? CreatePublicKeyCredentialRequest ?: return null
        val vault = TesseraApplication.of(this).vault
        return try {
            val caller = Passkeys.caller(this, request.callingAppInfo, created.clientDataHash)
            val (passkey, json) = WebAuthn.register(created.requestJson, caller, Passkeys.stored(vault.entries.value))
            val title = Passkeys.save(vault, passkey)
            vault.touchSession(fillTarget())
            Diagnostics.log("passkey", "saved a new passkey for ${passkey.rpId} from ${caller.origin} in the entry $title")
            Toast.makeText(this, getString(R.string.credentials_passkey_saved, title), Toast.LENGTH_SHORT).show()
            Intent().also { PendingIntentHandler.setCreateCredentialResponse(it, CreatePublicKeyCredentialResponse(json)) }
        } catch (refused: WebAuthnException) {
            Diagnostics.log("passkey", "refused to save a passkey: ${refused.message}")
            Intent().also { PendingIntentHandler.setCreateCredentialException(it, CreatePublicKeyCredentialDomException(domError(refused), refused.message)) }
        }
    }

    private fun domError(refused: WebAuthnException): DomError = when (refused.reason) {
        WebAuthnException.Reason.NotAllowed -> NotAllowedError()
        WebAuthnException.Reason.InvalidState -> InvalidStateError()
        WebAuthnException.Reason.NotSupported -> NotSupportedError()
        WebAuthnException.Reason.Security -> SecurityError()
        WebAuthnException.Reason.Data -> DataError()
    }

    companion object {
        private const val MODE = "mode"
        private const val ENTRY = "entry"
        private val requests = AtomicInteger()

        private fun pending(context: Context, mode: Mode, entry: String? = null): PendingIntent = PendingIntent.getActivity(
            context,
            requests.incrementAndGet(),
            Intent(context, CredentialActivity::class.java).putExtra(MODE, mode.name).putExtra(ENTRY, entry),
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        fun unlocking(context: Context) = pending(context, Mode.Unlock)

        fun getting(context: Context, entry: String) = pending(context, Mode.Get, entry)

        fun saving(context: Context) = pending(context, Mode.Save)

        fun signingIn(context: Context, entry: String) = pending(context, Mode.Passkey, entry)

        fun savingPasskey(context: Context) = pending(context, Mode.SavePasskey)
    }
}
