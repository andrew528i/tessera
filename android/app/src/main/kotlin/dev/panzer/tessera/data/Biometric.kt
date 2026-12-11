package dev.panzer.tessera.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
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

    val enrolled: Boolean
        get() = file.exists() && keyStore.containsAlias(ALIAS)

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
            throw FingerprintsChanged(NEW_FINGERPRINT)
        } catch (_: GeneralSecurityException) {
            disable()
            throw FingerprintsChanged(BROKEN_KEY)
        }
    }

    fun store(cipher: Cipher, secret: ByteArray) {
        val sealed = cipher.doFinal(secret)
        val temporary = File(file.parentFile, "${file.name}.tmp")
        temporary.writeBytes(cipher.iv + sealed)
        temporary.renameTo(file)
        secret.fill(0)
    }

    fun open(cipher: Cipher): ByteArray {
        val bytes = file.readBytes()
        return cipher.doFinal(bytes, IV_LENGTH, bytes.size - IV_LENGTH)
    }

    fun disable() {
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
                        val outcome = if (errorCode == BiometricPrompt.ERROR_NEGATIVE_BUTTON) Outcome.UsePassword else Outcome.Cancelled
                        if (continuation.isActive) continuation.resume(outcome)
                    }
                },
            )
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setNegativeButtonText("Use password")
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                .build()
            prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
            continuation.invokeOnCancellation { prompt.cancelAuthentication() }
        }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "tessera.unlock"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_LENGTH = 12
        const val TAG_BITS = 128
        const val NEW_FINGERPRINT = "A new fingerprint was added. Unlock with the master password once."
        const val BROKEN_KEY = "The phone lost the fingerprint key. Unlock with the master password once to set it up again."
    }
}

class FingerprintsChanged(message: String) : Exception(message)
