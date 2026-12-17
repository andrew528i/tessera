package dev.panzer.tessera

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.WebsiteIcons
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.WebsiteIconStore
import uniffi.tessera.websiteIconSize

@RunWith(AndroidJUnit4::class)
class WebsiteIconsTest {
    @Test
    fun anInstalledAppIconIsReadOffTheMainThreadAndKept() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val icon = runBlocking { WebsiteIcons.appIcon(context, context.packageName) }
        assertEquals(128, icon?.width)
        assertEquals(128, icon?.height)
        val again = runBlocking { WebsiteIcons.appIcon(context, context.packageName) }
        assertEquals(128, again?.width)
        assertNull(runBlocking { WebsiteIcons.appIcon(context, "no.such.package.installed") })
    }
    @Test
    fun aStoredIconComesBackFromTheCoreAsATile() {
        val directory = File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "website-icons-test").apply {
            deleteRecursively()
            mkdirs()
        }
        val green = Color.rgb(88, 204, 2)
        val icon = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888).also { bitmap ->
            Canvas(bitmap).apply {
                drawColor(green)
                drawRect(8f, 8f, 56f, 56f, Paint().apply { color = Color.WHITE })
            }
        }
        File(directory, "example.com.png").outputStream().use { icon.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val store = WebsiteIconStore(directory.path, "Tessera test")
        val size = websiteIconSize().toInt()
        val pixels = store.cached("example.com")!!
        assertEquals(size * size * 4, pixels.size)
        val tile = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(pixels)) }
        assertEquals("the brand colour fills the tile", green, tile.getPixel(4, 4))
        assertEquals(Color.WHITE, tile.getPixel(size / 2, size / 2))
        assertNull("nothing stored and no fetch asked for", store.cached("missing.example"))
        store.clear()
        assertNull(store.cached("example.com"))
        directory.deleteRecursively()
    }
}
