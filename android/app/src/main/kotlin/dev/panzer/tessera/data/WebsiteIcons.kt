package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.LruCache
import android.webkit.WebSettings
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.createBitmap
import dev.panzer.tessera.TesseraApplication
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import uniffi.tessera.WebsiteIconStore
import uniffi.tessera.websiteIconFetchAllowed
import uniffi.tessera.websiteIconSize

object WebsiteIcons {
    private const val CHROME = "143"
    private val memory = LruCache<String, Bitmap>(128)
    private val size = websiteIconSize().toInt()

    @Volatile
    private var store: WebsiteIconStore? = null

    @Volatile
    var onRetry: ((String) -> Unit)? = null

    suspend fun load(context: Context, url: String, fetch: Boolean = true): ImageBitmap? {
        val host = Search.site(url) ?: return null
        if (!enabled(context)) return null
        memory.get(host)?.let { return it.asImageBitmap() }
        val allowed = allowed(context, host)
        if (allowed) shared(context, host)?.let { return it }
        val data = fetched(host) { if (fetch && allowed) store(context).loadIcon(host, onVpn(context)) else store(context).cachedIcon(host) }
        if (data != null && allowed) remember(context, host, data)
        return data?.let { bitmap(it.pixels) }?.also { memory.put(host, it) }?.asImageBitmap()
    }

    suspend fun retry(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        if (!enabled(context)) return null
        if (!allowed(context, host)) return null
        onRetry?.invoke(host)
        val data = fetched(host) { store(context).retry(host, onVpn(context)) } ?: return null
        remember(context, host, data)
        return data.let { bitmap(it.pixels) }?.also { memory.put(host, it) }?.asImageBitmap()
    }

    suspend fun refresh(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        if (!enabled(context)) return null
        if (!allowed(context, host)) return null
        val data = fetched(host) { store(context).refreshIcon(host, onVpn(context)) } ?: return null
        remember(context, host, data)
        return data.let { bitmap(it.pixels) }?.also { memory.put(host, it) }?.asImageBitmap()
    }

    fun clear(context: Context) {
        memory.evictAll()
        store(context).clear()
    }

    private suspend fun shared(context: Context, host: String): ImageBitmap? {
        val application = context.applicationContext as TesseraApplication
        val shared = application.vault.websiteIcon(host) ?: return null
        if (!shared.good) return null
        val adopted = withContext(Dispatchers.IO) { store(context).adopt(host, shared.icon, shared.quality) }
        if (!adopted) return null
        val pixels = withContext(Dispatchers.IO) { store(context).cachedIcon(host)?.pixels } ?: return null
        val bitmap = bitmap(pixels)
        memory.put(host, bitmap)
        return bitmap.asImageBitmap()
    }

    private suspend fun <T> fetched(host: String, pixels: () -> T?): T? = withContext(Dispatchers.IO) { pixels() }

    private suspend fun remember(context: Context, host: String, data: uniffi.tessera.IconInfo) {
        if (!data.good) return
        val application = context.applicationContext as TesseraApplication
        runCatching { application.vault.rememberWebsiteIcon(host, data.png, data.quality) }
    }

    private suspend fun enabled(context: Context): Boolean =
        (context.applicationContext as dev.panzer.tessera.TesseraApplication).settings.values.first().websiteIcons

    private fun allowed(context: Context, host: String): Boolean {
        val vault = (context.applicationContext as TesseraApplication).vault
        return websiteIconFetchAllowed(vault.isHidden(), host)
    }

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
