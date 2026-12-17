package dev.panzer.tessera.data

import android.content.Context
import android.content.pm.ApplicationInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.AdaptiveIconDrawable
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import java.io.ByteArrayOutputStream
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.tessera.Entry
import uniffi.tessera.websiteIconSize

object Apps {
    private const val ICON_SIZE = 192
    private const val BACKFILL_PAUSE_MS = 40L
    private val size = websiteIconSize().toInt()
    private val installedCache = LruCache<String, Installed>(64)
    private val backfillLock = Mutex()
    private val lastRemembered = mutableMapOf<String, Long>()

    class Resolved(val name: String, val icon: ImageBitmap?, val installed: Boolean)

    private class Installed(val name: String?, val bitmap: Bitmap, val png: ByteArray, val updated: Long)

    suspend fun resolve(context: Context, packageName: String, vault: Vault): Resolved {
        val installed = installed(context, packageName)
        if (installed != null) {
            val label = installed.name?.trim()?.takeIf { it.isNotEmpty() }
            if (label != null) remember(vault, packageName, installed)
            val name = label ?: storedName(vault, packageName) ?: Matcher.title(context, Target(null, packageName))
            return Resolved(name, installed.bitmap.asImageBitmap(), true)
        }
        val stored = vault.app(packageName)
        val storedName = stored?.name?.trim()?.takeIf { it.isNotEmpty() }
        val name = storedName ?: Matcher.title(context, Target(null, packageName))
        return Resolved(name, stored?.icon?.let(::decode)?.asImageBitmap(), false)
    }

    suspend fun backfill(context: Context, vault: Vault, entries: List<Entry>, only: String? = null) {
        val packages = entries.asSequence()
            .flatMap { it.urls.asSequence() }
            .mapNotNull(::packageOf)
            .filter { only == null || it == only }
            .distinct()
            .toList()
        if (packages.isEmpty()) return
        backfillLock.withLock {
            for (packageName in packages) {
                val installed = installed(context, packageName) ?: continue
                remember(vault, packageName, installed)
                delay(BACKFILL_PAUSE_MS)
            }
        }
    }

    fun invalidate(packageName: String) {
        val packageKey = packageName.trim().lowercase()
        installedCache.remove(packageKey)
        lastRemembered.remove(packageKey)
    }

    private suspend fun remember(vault: Vault, packageName: String, installed: Installed): Boolean {
        val label = installed.name?.trim()?.takeIf { it.isNotEmpty() } ?: return false
        if (lastRemembered[packageName] == installed.updated) return false
        val saved = vault.rememberApp(packageName, label, installed.png)
        lastRemembered[packageName] = installed.updated
        return saved
    }

    private suspend fun storedName(vault: Vault, packageName: String): String? =
        vault.app(packageName)?.name?.trim()?.takeIf { it.isNotEmpty() }

    private suspend fun installed(context: Context, packageName: String): Installed? = withContext(Dispatchers.IO) {
        runCatching {
            val manager = context.packageManager
            val info = manager.getPackageInfo(packageName, 0)
            val cached = installedCache.get(packageName)
            if (cached != null && cached.updated == info.lastUpdateTime) return@runCatching cached
            val application = info.applicationInfo ?: return@runCatching null
            val label = manager.getApplicationLabel(application).toString().trim().takeIf { it.isNotEmpty() }
            val bitmap = icon(context, manager, application)
            val bytes = ByteArrayOutputStream().use { out ->
                bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
                out.toByteArray()
            }
            Installed(label, bitmap, bytes, info.lastUpdateTime).also { installedCache.put(packageName, it) }
        }.getOrNull()
    }

    private fun icon(context: Context, manager: android.content.pm.PackageManager, application: ApplicationInfo): Bitmap {
        val drawable = manager.getApplicationIcon(application)
        val composed = Bitmap.createBitmap(ICON_SIZE, ICON_SIZE, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(composed)
        if (drawable is AdaptiveIconDrawable) {
            drawable.background?.let { layer ->
                layer.setBounds(0, 0, ICON_SIZE, ICON_SIZE)
                layer.draw(canvas)
            }
            drawable.foreground?.let { layer ->
                layer.setBounds(0, 0, ICON_SIZE, ICON_SIZE)
                layer.draw(canvas)
            }
        } else {
            val width = drawable.intrinsicWidth.takeIf { it > 0 } ?: ICON_SIZE
            val height = drawable.intrinsicHeight.takeIf { it > 0 } ?: ICON_SIZE
            val scale = minOf(ICON_SIZE.toFloat() / width, ICON_SIZE.toFloat() / height)
            val drawnWidth = (width * scale).roundToInt().coerceIn(1, ICON_SIZE)
            val drawnHeight = (height * scale).roundToInt().coerceIn(1, ICON_SIZE)
            val left = (ICON_SIZE - drawnWidth) / 2
            val top = (ICON_SIZE - drawnHeight) / 2
            drawable.setBounds(left, top, left + drawnWidth, top + drawnHeight)
            drawable.draw(canvas)
        }
        return rounded(composed)
    }

    private fun rounded(source: Bitmap): Bitmap {
        val side = ICON_SIZE.toFloat()
        val output = Bitmap.createBitmap(ICON_SIZE, ICON_SIZE, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(output)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
            shader = BitmapShader(source, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
        }
        val radius = side * 0.28f
        canvas.drawRoundRect(RectF(0f, 0f, side, side), radius, radius, paint)
        return output
    }

    private fun packageOf(url: String): String? = url.trim().lowercase()
        .takeIf { it.startsWith("androidapp://") }
        ?.removePrefix("androidapp://")
        ?.trim()
        ?.takeIf { it.isNotEmpty() }

    private fun decode(bytes: ByteArray): Bitmap? = runCatching {
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return null
        val fitted = if (bitmap.width == size && bitmap.height == size) bitmap else Bitmap.createScaledBitmap(bitmap, size, size, true)
        rounded(fitted)
    }.getOrNull()
}
