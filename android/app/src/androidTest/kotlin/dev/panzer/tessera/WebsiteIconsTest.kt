package dev.panzer.tessera

import android.graphics.Color
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.panzer.tessera.data.WebsiteIcons
import org.junit.Assert.assertEquals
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
}
