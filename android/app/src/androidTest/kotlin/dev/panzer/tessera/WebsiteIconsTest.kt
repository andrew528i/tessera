package dev.panzer.tessera

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.panzer.tessera.data.IconTiles
import dev.panzer.tessera.data.WebsiteIcons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class WebsiteIconsTest {
    @Test
    fun anSvgIconIsDrawnSharpAtFullSize() {
        val withViewBox = WebsiteIcons.drawn("""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#336699"/></svg>""")!!
        assertEquals(192, withViewBox.width)
        assertEquals(Color.parseColor("#336699"), withViewBox.getPixel(96, 96))
        val sizedOnly = WebsiteIcons.drawn("""<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="8" fill="#ff0000"/></svg>""")!!
        assertEquals("an icon with only a width and height fills the picture", Color.RED, sizedOnly.getPixel(96, 96))
        val both = WebsiteIcons.drawn("""<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect x="16" y="16" width="16" height="16" fill="#00ff00"/></svg>""")!!
        assertEquals("a small declared size does not shrink the drawing", Color.GREEN, both.getPixel(150, 150))
        assertEquals(0, both.getPixel(40, 40))
    }

    @Test
    fun brokenSvgGivesNoIcon() {
        assertNull(WebsiteIcons.drawn("<svg"))
        assertNull(WebsiteIcons.drawn("not an image at all"))
    }

    private fun icon(size: Int, draw: Canvas.() -> Unit): Bitmap =
        Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888).also { Canvas(it).draw() }

    private fun Canvas.square(left: Float, top: Float, right: Float, bottom: Float, color: Int) =
        drawRect(left, top, right, bottom, Paint().apply { this.color = color })

    @Test
    fun aFullBleedIconKeepsItsColourAndGetsTheSameMarginAsEveryOther() {
        val green = Color.rgb(88, 204, 2)
        val tile = IconTiles.tile(icon(64) { drawColor(green); square(8f, 8f, 56f, 56f, Color.WHITE) })
        assertEquals(IconTiles.SIZE, tile.width)
        assertEquals(green, tile.getPixel(4, 4))
        assertEquals(Color.WHITE, tile.getPixel(96, 96))
        assertEquals("the glyph is scaled to the shared margin", green, tile.getPixel(30, 96))
    }

    @Test
    fun aColouredSquareOnWhitePaddingBecomesTheTileColour() {
        val orange = Color.rgb(255, 153, 0)
        val tile = IconTiles.tile(icon(96) {
            drawColor(Color.WHITE)
            square(12f, 12f, 84f, 84f, orange)
            square(36f, 44f, 60f, 52f, Color.BLACK)
        })
        assertEquals("no white padding is left around the brand colour", orange, tile.getPixel(4, 4))
        assertEquals(Color.BLACK, tile.getPixel(96, 96))
    }

    @Test
    fun aRoundLogoFillsTheTileWithItsColour() {
        val navy = Color.rgb(23, 26, 33)
        val tile = IconTiles.tile(icon(96) {
            drawCircle(48f, 48f, 46f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = navy })
            square(40f, 40f, 56f, 56f, Color.WHITE)
        })
        assertEquals(navy, tile.getPixel(4, 4))
        assertEquals(Color.WHITE, tile.getPixel(96, 96))
    }

    @Test
    fun aTransparentLogoGetsATileItStandsOutOn() {
        val dark = IconTiles.tile(icon(64) { square(16f, 16f, 48f, 48f, Color.BLACK) })
        assertEquals("a dark logo sits on white", Color.WHITE, dark.getPixel(4, 4))
        val light = IconTiles.tile(icon(64) { square(16f, 16f, 48f, 48f, Color.WHITE) })
        assertNotEquals("a light logo sits on a dark tile", Color.WHITE, light.getPixel(4, 4))
        assertEquals(Color.WHITE, light.getPixel(96, 96))
    }
}
