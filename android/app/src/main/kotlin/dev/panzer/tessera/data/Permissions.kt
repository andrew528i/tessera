package dev.panzer.tessera.data

import android.content.Context
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat

object Permissions {
    fun missing(context: Context, vararg names: String): List<String> =
        names.filter { known(context, it) && ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED }

    private fun known(context: Context, name: String): Boolean =
        runCatching { context.packageManager.getPermissionInfo(name, 0) }.isSuccess
}
