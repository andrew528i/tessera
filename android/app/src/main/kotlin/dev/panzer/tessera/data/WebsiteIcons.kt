package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.RectF
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.LruCache
import android.webkit.WebSettings
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.caverock.androidsvg.SVG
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
    private const val SMALLEST = 16
    private const val MAX_REDIRECTS = 5
    private const val RULES = "3"
    private const val FULL = 192
    private const val RETRY_MILLIS = 7L * 24 * 60 * 60 * 1000
    private const val SHARP = 96
    private const val SHARPEN_MILLIS = 24L * 60 * 60 * 1000
    private const val VIA_VPN = "vpn"
    private const val DIRECT = "direct"
    private const val CHROME = "143"
    private val memory = LruCache<String, Bitmap>(128)
    private val locks = ConcurrentHashMap<String, Mutex>()
    private val sizes = ConcurrentHashMap<String, Int>()
    private val attempts = ConcurrentHashMap<String, Attempt>()

    private class Attempt(val at: Long?, val viaVpn: Boolean)

    suspend fun load(context: Context, url: String, fetch: Boolean = true): ImageBitmap? {
        val host = Search.site(url) ?: return null
        memory.get(host)?.let { return it.asImageBitmap() }
        val app = context.applicationContext as dev.panzer.tessera.TesseraApplication
        if (!app.settings.values.first().websiteIcons) return null
        return locks.getOrPut(host) { Mutex() }.withLock {
            memory.get(host)?.asImageBitmap() ?: withContext(Dispatchers.IO) {
                (cached(context, host) ?: if (fetch) fetched(context, host) else null)?.also { sizes[host] = minOf(it.width, it.height) }?.let(IconTiles::tile)
            }
                ?.also { memory.put(host, it) }
                ?.asImageBitmap()
        }
    }

    suspend fun sharper(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        val size = sizes[host] ?: return null
        if (size >= SHARP) return null
        val known = attempts[host]
        if (known != null && !known.viaVpn && System.currentTimeMillis() - (known.at ?: 0) < SHARPEN_MILLIS) return null
        val app = context.applicationContext as dev.panzer.tessera.TesseraApplication
        if (!app.settings.values.first().websiteIcons) return null
        return locks.getOrPut(host) { Mutex() }.withLock {
            withContext(Dispatchers.IO) {
                val current = sizes[host] ?: return@withContext null
                val marker = File(directory(context), "$host.small")
                val last = attempts.getOrPut(host) {
                    if (marker.exists()) Attempt(marker.lastModified(), runCatching { marker.readText() }.getOrNull() == VIA_VPN) else Attempt(null, false)
                }
                val vpn = onVpn(context)
                val now = System.currentTimeMillis()
                if (!sharpenDue(current, last.at, last.viaVpn, vpn, now)) return@withContext null
                val better = best(host, browser(context))?.takeIf { it.quality > current }
                if (better == null) {
                    marker.writeText(if (vpn) VIA_VPN else DIRECT)
                    attempts[host] = Attempt(now, vpn)
                    return@withContext null
                }
                store(context, host, better.bitmap, vpn)
                IconTiles.tile(better.bitmap).also { memory.put(host, it) }
            }
        }?.asImageBitmap()
    }

    suspend fun refresh(context: Context, url: String): ImageBitmap? {
        val host = Search.site(url) ?: return null
        val app = context.applicationContext as dev.panzer.tessera.TesseraApplication
        if (!app.settings.values.first().websiteIcons) return null
        return locks.getOrPut(host) { Mutex() }.withLock {
            withContext(Dispatchers.IO) {
                val current = sizes[host] ?: cached(context, host)?.let { minOf(it.width, it.height) }
                val found = best(host, browser(context))?.takeIf { current == null || it.quality >= current } ?: return@withContext null
                store(context, host, found.bitmap, onVpn(context))
                File(directory(context), "$host.missing").delete()
                IconTiles.tile(found.bitmap).also { memory.put(host, it) }
            }
        }?.asImageBitmap()
    }

    internal fun sharpenDue(size: Int, lastAttempt: Long?, lastViaVpn: Boolean, onVpn: Boolean, now: Long): Boolean = when {
        size >= SHARP -> false
        lastAttempt == null -> true
        lastViaVpn && !onVpn -> true
        else -> now - lastAttempt >= SHARPEN_MILLIS
    }

    private fun onVpn(context: Context): Boolean {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return false
        return manager.getNetworkCapabilities(manager.activeNetwork)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
    }

    private fun store(context: Context, host: String, bitmap: Bitmap, vpn: Boolean) {
        File(directory(context), "$host.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val size = minOf(bitmap.width, bitmap.height)
        sizes[host] = size
        val marker = File(directory(context), "$host.small")
        if (size < SHARP) {
            marker.writeText(if (vpn) VIA_VPN else DIRECT)
            attempts[host] = Attempt(System.currentTimeMillis(), vpn)
        } else {
            marker.delete()
            attempts.remove(host)
        }
    }

    fun clear(context: Context) {
        memory.evictAll()
        sizes.clear()
        attempts.clear()
        directory(context).listFiles()?.forEach { it.delete() }
    }

    private fun browser(context: Context): String {
        val version = runCatching { WebSettings.getDefaultUserAgent(context) }.getOrNull()?.let { Regex("""Chrome/(\d+)""").find(it)?.groupValues?.get(1) } ?: CHROME
        return "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/$version.0.0.0 Mobile Safari/537.36"
    }

    private fun directory(context: Context) = File(context.cacheDir, "website-icons").apply { mkdirs() }

    private fun cached(context: Context, host: String): Bitmap? {
        val file = File(directory(context), "$host.png")
        return if (file.exists()) BitmapFactory.decodeFile(file.path) else null
    }

    private fun fetched(context: Context, host: String): Bitmap? {
        File(directory(context), "$host.none").delete()
        val missing = File(directory(context), "$host.missing")
        val fresh = missing.exists() && System.currentTimeMillis() - missing.lastModified() < RETRY_MILLIS
        if (fresh && runCatching { missing.readText() }.getOrNull() == RULES) return null
        val bitmap = best(host, browser(context))?.bitmap
        if (bitmap == null) {
            missing.writeText(RULES)
            return null
        }
        store(context, host, bitmap, onVpn(context))
        missing.delete()
        return bitmap
    }

    private fun best(host: String, agent: String): Picture? {
        val base = host.split('.').takeLast(2).joinToString(".")
        val candidates = listOf(host, base).distinct().asSequence().flatMap { site ->
            val visit = visit("https://$site/", agent)
            val declared = visit?.html?.let { html -> IconLinks.declared(html, visit.address) }.orEmpty()
            val manifest = visit?.html?.let { html -> IconLinks.manifest(html, visit.address) }
            val listed = sequence {
                if (manifest != null) download(manifest.toString(), agent)?.let { yieldAll(IconLinks.manifestIcons(String(it, Charsets.UTF_8), manifest)) }
            }
            val hosts = (listOf(site) + visit?.hosts.orEmpty()).distinct()
            declared.asSequence() + listed + hosts.asSequence().flatMap { name ->
                sequenceOf(
                    "https://$name/apple-touch-icon.png",
                    "https://$name/apple-touch-icon-precomposed.png",
                    "https://$name/favicon.svg",
                    "https://$name/favicon.ico",
                )
            }
        }
        var chosen: Picture? = null
        for (address in candidates.distinct()) {
            val found = picture(address, agent) ?: continue
            if (found.quality > (chosen?.quality ?: 0)) chosen = found
            if (found.quality >= FULL) break
        }
        return chosen
    }

    private class Visit(val html: String?, val address: URL, val hosts: List<String>)

    private fun visit(start: String, agent: String): Visit? = runCatching {
        var address = URL(start)
        val hosts = mutableListOf(address.host)
        repeat(MAX_REDIRECTS + 1) {
            val connection = address.openConnection() as HttpURLConnection
            connection.connectTimeout = 5_000
            connection.readTimeout = 5_000
            connection.instanceFollowRedirects = false
            connection.setRequestProperty("User-Agent", agent)
            try {
                val code = connection.responseCode
                if (code in 300..399) {
                    val next = connection.getHeaderField("Location")?.let { URL(address, it) }
                    if (next == null || next.protocol != "https") return@runCatching Visit(null, address, hosts)
                    address = next
                    hosts += next.host
                    return@repeat
                }
                val html = if (code == HttpURLConnection.HTTP_OK) String(connection.inputStream.use { it.readNBytes(MAX_BYTES) }, Charsets.UTF_8) else null
                return@runCatching Visit(html, address, hosts)
            } finally {
                connection.disconnect()
            }
        }
        Visit(null, address, hosts)
    }.getOrNull()

    private class Picture(val bitmap: Bitmap, val quality: Int)

    private fun picture(address: String, agent: String): Picture? {
        val bytes = download(address, agent) ?: return null
        val head = String(bytes, 0, minOf(bytes.size, 512), Charsets.UTF_8).trimStart()
        if (head.startsWith("<svg") || (head.startsWith("<?xml") && "<svg" in head)) {
            return drawn(String(bytes, Charsets.UTF_8))?.let { Picture(it, FULL) }
        }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            ?.takeIf { it.width >= SMALLEST && it.height >= SMALLEST && IconLinks.square(it.width, it.height) }
            ?.let { Picture(it, minOf(it.width, it.height)) }
    }

    internal fun drawn(text: String): Bitmap? = runCatching {
        val svg = SVG.getFromString(text)
        if (svg.documentViewBox == null && svg.documentWidth > 0 && svg.documentHeight > 0) {
            svg.setDocumentViewBox(0f, 0f, svg.documentWidth, svg.documentHeight)
        }
        svg.setDocumentWidth("100%")
        svg.setDocumentHeight("100%")
        Bitmap.createBitmap(FULL, FULL, Bitmap.Config.ARGB_8888).also { bitmap ->
            svg.renderToCanvas(Canvas(bitmap), RectF(0f, 0f, FULL.toFloat(), FULL.toFloat()))
        }
    }.getOrNull()

    private fun download(address: String, agent: String): ByteArray? = runCatching {
        val connection = URL(address).openConnection() as HttpURLConnection
        connection.connectTimeout = 5_000
        connection.readTimeout = 5_000
        connection.instanceFollowRedirects = true
        connection.setRequestProperty("User-Agent", agent)
        try {
            if (connection.responseCode != HttpURLConnection.HTTP_OK) return@runCatching null
            val bytes = connection.inputStream.use { input ->
                val buffer = input.readNBytes(MAX_BYTES + 1)
                if (buffer.size > MAX_BYTES) return@runCatching null
                buffer
            }
            bytes
        } finally {
            connection.disconnect()
        }
    }.getOrNull()
}
