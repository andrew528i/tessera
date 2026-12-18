package dev.panzer.tessera.ui.components

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class IconTileTest {
    private fun pixels(bitmap: Bitmap): IntArray = IntArray(bitmap.width * bitmap.height).also { bitmap.asImageBitmap().readPixels(it) }

    @Test
    fun aWhiteTileBecomesTransparentWithItsDarkLogoTurnedWhite() {
        val bitmap = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.WHITE)
        bitmap.setPixel(8, 8, Color.BLACK)
        val result = normalizeIcon(bitmap.asImageBitmap())
        val out = IntArray(16 * 16)
        result.readPixels(out)
        assertEquals(0, out[0] ushr 24)
        assertEquals(0xFFFFFFFF.toInt(), out[8 * 16 + 8])
    }

    @Test
    fun aDarkTileKeepsItsBackgroundAndColours() {
        val bitmap = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.rgb(0x1c, 0x1f, 0x23))
        bitmap.setPixel(8, 8, Color.rgb(0xfc, 0x6d, 0x26))
        val result = normalizeIcon(bitmap.asImageBitmap())
        val out = IntArray(16 * 16)
        result.readPixels(out)
        assertEquals(0xFF1C1F23.toInt(), out[0])
        assertEquals(0xFFFC6D26.toInt(), out[8 * 16 + 8])
    }
}
