package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

object WebsiteIcons {
    private const val MAX_BYTES = 512 * 1024
    private const val MIN_SIZE = 32
    private const val RETRY_MILLIS = 7L * 24 * 60 * 60 * 1000
    private val memory = LruCache<String, Bitmap>(128)
    private val locks = ConcurrentHashMap<String, Mutex>()

    suspend fun load(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        memory.get(host)?.let { return it.asImageBitmap() }
        val app = context.applicationContext as dev.panzer.tessera.TesseraApplication
        if (!app.settings.values.first().websiteIcons) return null
        return locks.getOrPut(host) { Mutex() }.withLock {
            memory.get(host)?.asImageBitmap() ?: withContext(Dispatchers.IO) { cached(context, host) ?: fetched(context, host) }
                ?.also { memory.put(host, it) }
                ?.asImageBitmap()
        }
    }

    fun clear(context: Context) {
        memory.evictAll()
        directory(context).listFiles()?.forEach { it.delete() }
    }

    private fun directory(context: Context) = File(context.cacheDir, "website-icons").apply { mkdirs() }

    private fun cached(context: Context, host: String): Bitmap? {
        val file = File(directory(context), "$host.png")
        return if (file.exists()) BitmapFactory.decodeFile(file.path) else null
    }

    private fun fetched(context: Context, host: String): Bitmap? {
        val missing = File(directory(context), "$host.none")
        if (missing.exists() && System.currentTimeMillis() - missing.lastModified() < RETRY_MILLIS) return null
        val base = host.split('.').takeLast(2).joinToString(".")
        val candidates = listOf(host, base).distinct().flatMap { site ->
            listOf("https://$site/apple-touch-icon.png", "https://$site/apple-touch-icon-precomposed.png", "https://$site/favicon.ico")
        }
        val bitmap = candidates.firstNotNullOfOrNull { download(it) }
        if (bitmap == null) {
            missing.writeText("")
            return null
        }
        File(directory(context), "$host.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        missing.delete()
        return bitmap
    }

    private fun download(address: String): Bitmap? = runCatching {
        val connection = URL(address).openConnection() as HttpURLConnection
        connection.connectTimeout = 5_000
        connection.readTimeout = 5_000
        connection.instanceFollowRedirects = true
        connection.setRequestProperty("User-Agent", "Mozilla/5.0 (Linux; Android 17) Tessera")
        try {
            if (connection.responseCode != HttpURLConnection.HTTP_OK) return@runCatching null
            val bytes = connection.inputStream.use { input ->
                val buffer = input.readNBytes(MAX_BYTES + 1)
                if (buffer.size > MAX_BYTES) return@runCatching null
                buffer
            }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.takeIf { it.width >= MIN_SIZE && it.height >= MIN_SIZE }
        } finally {
            connection.disconnect()
        }
    }.getOrNull()
}
