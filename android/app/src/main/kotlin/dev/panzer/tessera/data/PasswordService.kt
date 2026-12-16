package dev.panzer.tessera.data

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.core.net.toUri
import dev.panzer.tessera.credentials.TesseraCredentialService

object PasswordService {
    val unified: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM

    fun passkeysOn(context: Context): Boolean? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return null
        return runCatching {
            context.getSystemService(android.credentials.CredentialManager::class.java)
                ?.isEnabledCredentialProviderService(ComponentName(context, TesseraCredentialService::class.java))
        }.getOrNull()
    }

    fun choose(context: Context) {
        val app = "package:${context.packageName}".toUri()
        if (unified && runCatching { context.startActivity(Intent(Settings.ACTION_CREDENTIAL_PROVIDER, app)) }.isSuccess) return
        context.startActivity(Intent(Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, app))
    }
}
