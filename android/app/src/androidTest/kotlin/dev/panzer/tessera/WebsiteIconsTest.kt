package dev.panzer.tessera

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.panzer.tessera.data.IconTiles
import dev.panzer.tessera.data.WebsiteIcons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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

    @Test
    fun aBlurryIconIsLookedUpAgainOnceTheVpnIsOff() {
        val hour = 60 * 60 * 1000L
        val now = 1_800_000_000_000L
        assertTrue("an icon found before this rule existed gets one more try", WebsiteIcons.sharpenDue(32, null, false, false, now))
        assertTrue("leaving the VPN is reason enough to try again at once", WebsiteIcons.sharpenDue(32, now - hour, true, false, now))
        assertFalse("still on the VPN it waits a day", WebsiteIcons.sharpenDue(32, now - hour, true, true, now))
        assertFalse("a try without the VPN is not repeated within a day", WebsiteIcons.sharpenDue(32, now - hour, false, false, now))
        assertTrue(WebsiteIcons.sharpenDue(32, now - 25 * hour, false, false, now))
        assertFalse("sharp icons are never fetched again", WebsiteIcons.sharpenDue(96, null, true, false, now))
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
    fun aMulticolourLogoSitsOnWhiteInsteadOfAMixOfItsColours() {
        val tile = IconTiles.tile(icon(96) {
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            listOf(Color.rgb(234, 67, 53), Color.rgb(251, 188, 5), Color.rgb(52, 168, 83), Color.rgb(66, 133, 244)).forEachIndexed { quarter, colour ->
                paint.color = colour
                drawArc(4f, 4f, 92f, 92f, quarter * 90f, 90f, true, paint)
            }
        })
        assertEquals(Color.WHITE, tile.getPixel(4, 4))
    }

    @Test
    fun anAppIconPlateIsNotDrawnInsideTheTile() {
        val pink = Color.rgb(228, 0, 126)
        val tile = IconTiles.tile(icon(96) {
            drawRoundRect(2f, 2f, 94f, 94f, 20f, 20f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE })
            square(2f, 60f, 94f, 94f, Color.rgb(230, 230, 230))
            square(2f, 90f, 94f, 94f, Color.rgb(175, 175, 175))
            square(30f, 36f, 66f, 54f, pink)
        })
        assertEquals("the plate becomes the tile", Color.WHITE, tile.getPixel(4, 4))
        assertEquals("only the logo is scaled into the tile, the plate shading is not", Color.WHITE, tile.getPixel(96, 20))
        assertEquals(pink, tile.getPixel(96, 96))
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
