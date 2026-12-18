package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.AdaptiveIconDrawable
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.LruCache
import android.webkit.WebSettings
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.createBitmap
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import uniffi.tessera.WebsiteIconStore
import uniffi.tessera.websiteIconSize

object WebsiteIcons {
    private const val CHROME = "143"
    private const val APP_ICON = 128
    private val memory = LruCache<String, Bitmap>(128)
    private val size = websiteIconSize().toInt()

    @Volatile
    private var store: WebsiteIconStore? = null

    suspend fun appIcon(context: Context, packageName: String): ImageBitmap? {
        val key = "androidapp://$packageName"
        memory.get(key)?.let { return it.asImageBitmap() }
        val bitmap = withContext(Dispatchers.IO) {
            runCatching {
                val drawable = context.packageManager.getApplicationIcon(packageName)
                val output = createBitmap(APP_ICON, APP_ICON, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(output)
                if (drawable is AdaptiveIconDrawable) {
                    // The adaptive background is a launcher plate; the foreground is the
                    // product mark. Crop its 108dp safe-zone frame to the visible 72dp
                    // centre and compose it on the source's shared dark tile.
                    val layer = drawable.foreground ?: drawable
                    val over = APP_ICON / 4f
                    layer.setBounds(-over.toInt(), -over.toInt(), APP_ICON + over.toInt(), APP_ICON + over.toInt())
                    layer.draw(canvas)
                } else {
                    drawable.setBounds(0, 0, APP_ICON, APP_ICON)
                    drawable.draw(canvas)
                }
                output
            }.getOrNull()
        } ?: return null
        memory.put(key, bitmap)
        return bitmap.asImageBitmap()
    }

    suspend fun load(context: Context, url: String, fetch: Boolean = true): ImageBitmap? {
        val host = Search.site(url) ?: return null
        memory.get(host)?.let { return it.asImageBitmap() }
        if (!enabled(context)) return null
        return fetched(host) { if (fetch) store(context).load(host, onVpn(context)) else store(context).cached(host) }
    }

    suspend fun sharper(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        if (!enabled(context)) return null
        return fetched(host) { store(context).sharper(host, onVpn(context)) }
    }

    suspend fun refresh(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        if (!enabled(context)) return null
        return fetched(host) { store(context).refresh(host, onVpn(context)) }
    }

    fun clear(context: Context) {
        memory.evictAll()
        store(context).clear()
    }

    private suspend fun fetched(host: String, pixels: () -> ByteArray?): ImageBitmap? =
        withContext(Dispatchers.IO) { pixels()?.let(::bitmap) }?.also { memory.put(host, it) }?.asImageBitmap()

    private suspend fun enabled(context: Context): Boolean =
        (context.applicationContext as dev.panzer.tessera.TesseraApplication).settings.values.first().websiteIcons

    private fun bitmap(pixels: ByteArray): Bitmap =
        createBitmap(size, size, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(pixels)) }

    private fun store(context: Context): WebsiteIconStore = store ?: synchronized(this) {
        store ?: WebsiteIconStore(File(context.cacheDir, "website-icons").path, browser(context)).also { store = it }
    }

    private fun onVpn(context: Context): Boolean {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return false
        return manager.getNetworkCapabilities(manager.activeNetwork)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
    }

    private fun browser(context: Context): String {
        val version = runCatching { WebSettings.getDefaultUserAgent(context) }.getOrNull()?.let { Regex("""Chrome/(\d+)""").find(it)?.groupValues?.get(1) } ?: CHROME
        return "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/$version.0.0.0 Mobile Safari/537.36"
    }
}
