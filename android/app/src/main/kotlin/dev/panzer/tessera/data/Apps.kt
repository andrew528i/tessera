package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.drawable.toBitmap
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.tessera.websiteIconSize

object Apps {
    private const val ICON_SIZE = 192
    private val size = websiteIconSize().toInt()
    private val installedCache = LruCache<String, Installed>(64)

    class Resolved(val name: String, val icon: ImageBitmap?, val installed: Boolean)

    private class Installed(val name: String?, val bitmap: Bitmap, val png: ByteArray)

    suspend fun resolve(context: Context, packageName: String, vault: Vault): Resolved {
        val installed = installed(context, packageName)
        if (installed != null) {
            val label = installed.name?.trim()?.takeIf { it.isNotEmpty() }
            if (label != null) vault.rememberApp(packageName, label, installed.png)
            val name = label ?: storedName(vault, packageName) ?: Matcher.title(context, Target(null, packageName))
            return Resolved(name, installed.bitmap.asImageBitmap(), true)
        }
        val stored = vault.app(packageName)
        val storedName = stored?.name?.trim()?.takeIf { it.isNotEmpty() }
        val name = storedName ?: Matcher.title(context, Target(null, packageName))
        return Resolved(name, stored?.icon?.let(::decode)?.asImageBitmap(), false)
    }

    private suspend fun storedName(vault: Vault, packageName: String): String? =
        vault.app(packageName)?.name?.trim()?.takeIf { it.isNotEmpty() }

    private suspend fun installed(context: Context, packageName: String): Installed? {
        installedCache.get(packageName)?.let { return it }
        val packed = withContext(Dispatchers.IO) {
            runCatching {
                val manager = context.packageManager
                val info = manager.getApplicationInfo(packageName, 0)
                val label = manager.getApplicationLabel(info).toString().trim().takeIf { it.isNotEmpty() }
                val bitmap = manager.getApplicationIcon(packageName).toBitmap(ICON_SIZE, ICON_SIZE)
                val bytes = ByteArrayOutputStream().use { out ->
                    bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
                    out.toByteArray()
                }
                Installed(label, bitmap, bytes)
            }.getOrNull()
        } ?: return null
        installedCache.put(packageName, packed)
        return packed
    }

    private fun decode(bytes: ByteArray): Bitmap? = runCatching {
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return null
        if (bitmap.width == size && bitmap.height == size) bitmap else Bitmap.createScaledBitmap(bitmap, size, size, true)
    }.getOrNull()
}
