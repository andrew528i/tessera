package dev.panzer.tessera.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import androidx.annotation.StringRes
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricPrompt
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import dev.panzer.tessera.R
import java.io.File
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

class Biometric(private val context: Context) {
    private val file = File(context.filesDir, "biometric.bin")
    private val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    val available: Boolean
        get() = BiometricManager.from(context).canAuthenticate(BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS

    var enrolled: Boolean by mutableStateOf(file.exists() && keyStore.containsAlias(ALIAS))
        private set

    fun encrypter(): Cipher {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            cipher.init(Cipher.ENCRYPT_MODE, key() ?: createKey())
        } catch (_: GeneralSecurityException) {
            disable()
            cipher.init(Cipher.ENCRYPT_MODE, createKey())
        }
        return cipher
    }

    fun decrypter(): Cipher? {
        val key = key() ?: return null
        val bytes = runCatching { file.readBytes() }.getOrNull() ?: return null
        if (bytes.size <= IV_LENGTH) return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        return try {
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, bytes, 0, IV_LENGTH))
            cipher
        } catch (_: KeyPermanentlyInvalidatedException) {
            disable()
            throw FingerprintsChanged(R.string.error_new_biometric)
        } catch (_: GeneralSecurityException) {
            disable()
            throw FingerprintsChanged(R.string.error_broken_biometric_key)
        }
    }

    fun store(cipher: Cipher, secret: ByteArray) {
        val sealed = cipher.doFinal(secret)
        val temporary = File(file.parentFile, "${file.name}.tmp")
        temporary.writeBytes(cipher.iv + sealed)
        if (!temporary.renameTo(file)) {
            temporary.copyTo(file, overwrite = true)
            temporary.delete()
        }
        enrolled = true
        secret.fill(0)
    }

    fun open(cipher: Cipher): ByteArray {
        val bytes = file.readBytes()
        return cipher.doFinal(bytes, IV_LENGTH, bytes.size - IV_LENGTH)
    }

    fun disable() {
        enrolled = false
        file.delete()
        if (keyStore.containsAlias(ALIAS)) keyStore.deleteEntry(ALIAS)
    }

    private fun key(): SecretKey? = keyStore.getKey(ALIAS, null) as? SecretKey

    private fun createKey(): SecretKey {
        fun spec(strongBox: Boolean) = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .setInvalidatedByBiometricEnrollment(true)
            .setIsStrongBoxBacked(strongBox)
            .build()
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        return try {
            generator.init(spec(strongBox = true))
            generator.generateKey()
        } catch (_: StrongBoxUnavailableException) {
            generator.init(spec(strongBox = false))
            generator.generateKey()
        }
    }

    sealed interface Outcome {
        data class Passed(val cipher: Cipher) : Outcome
        data object UsePassword : Outcome
        data object Cancelled : Outcome
        data object Interrupted : Outcome
    }

    suspend fun authenticate(activity: FragmentActivity, cipher: Cipher, title: String): Outcome =
        suspendCancellableCoroutine { continuation ->
            val prompt = BiometricPrompt(
                activity,
                ContextCompat.getMainExecutor(activity),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        val passed = result.cryptoObject?.cipher
                        if (continuation.isActive) continuation.resume(if (passed != null) Outcome.Passed(passed) else Outcome.Cancelled)
                    }

                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        Diagnostics.log("unlock", "fingerprint prompt ended with error $errorCode")
                        val outcome = when (errorCode) {
                            BiometricPrompt.ERROR_NEGATIVE_BUTTON -> Outcome.UsePassword
                            BiometricPrompt.ERROR_CANCELED -> Outcome.Interrupted
                            else -> Outcome.Cancelled
                        }
                        if (continuation.isActive) continuation.resume(outcome)
                    }
                },
            )
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setNegativeButtonText(context.getString(R.string.biometric_use_password))
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build()
            prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
            continuation.invokeOnCancellation { prompt.cancelAuthentication() }
        }

    suspend fun confirm(activity: FragmentActivity, title: String): Boolean =
        suspendCancellableCoroutine { continuation ->
            val prompt = BiometricPrompt(
                activity,
                ContextCompat.getMainExecutor(activity),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        if (continuation.isActive) continuation.resume(true)
                    }

                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        if (continuation.isActive) continuation.resume(false)
                    }
                },
            )
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setNegativeButtonText(context.getString(R.string.settings_cancel))
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build()
            prompt.authenticate(info)
            continuation.invokeOnCancellation { prompt.cancelAuthentication() }
        }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "tessera.unlock"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_LENGTH = 12
        const val TAG_BITS = 128
    }
}

class FingerprintsChanged(@StringRes val reason: Int) : Exception()
