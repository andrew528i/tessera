package dev.panzer.tessera.ui.components

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.panzer.tessera.ui.theme.ThemeMode
import dev.panzer.tessera.ui.theme.TesseraTheme
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class IconTileTest {
    @get:Rule
    val compose = createComposeRule()

    private fun transparentLogo(): android.graphics.Bitmap {
        val bitmap = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.TRANSPARENT)
        for (x in 8 until 24) for (y in 8 until 24) bitmap.setPixel(x, y, Color.BLACK)
        return bitmap
    }

    @Test
    fun websiteAndAppLogosSitOnALightTileInBothThemesWithoutChangingTheirPixels() {
        var theme by mutableStateOf(ThemeMode.DARK)
        val icon = transparentLogo().asImageBitmap()
        compose.setContent {
            TesseraTheme(theme) {
                Box(Modifier.size(64.dp)) {
                    Tile("GitHub", icon, 64.dp, Modifier.testTag("tile"))
                }
            }
        }
        for (mode in listOf(ThemeMode.DARK, ThemeMode.LIGHT)) {
            theme = mode
            compose.waitForIdle()
            val pixels = compose.onNodeWithTag("tile").captureToImage().toPixelMap()
            val corner = pixels[1, 1]
            val center = pixels[pixels.width / 2, pixels.height / 2]
            assertTrue("the tile is light in $mode", corner.red > 0.9f && corner.green > 0.9f && corner.blue > 0.9f)
            assertTrue("the dark logo is not painted over in $mode", center.red < 0.1f && center.green < 0.1f && center.blue < 0.1f)
        }
    }

    @Test
    fun aWhiteBackgroundLogoKeepsItsOwnPixelsInsteadOfBeingInverted() {
        val bitmap = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.WHITE)
        for (x in 4 until 12) for (y in 4 until 12) bitmap.setPixel(x, y, Color.BLACK)
        var theme by mutableStateOf(ThemeMode.DARK)
        compose.setContent {
            TesseraTheme(theme) {
                Box(Modifier.size(64.dp)) {
                    Tile("GitHub", bitmap.asImageBitmap(), 64.dp, Modifier.testTag("whiteLogo"))
                }
            }
        }
        compose.waitForIdle()
        val pixels = compose.onNodeWithTag("whiteLogo").captureToImage().toPixelMap()
        val corner = pixels[1, 1]
        val center = pixels[pixels.width / 2, pixels.height / 2]
        assertTrue("the white background stays white", corner.red > 0.9f && corner.green > 0.9f && corner.blue > 0.9f)
        assertTrue("the dark mark stays dark", center.red < 0.1f && center.green < 0.1f && center.blue < 0.1f)
    }
}
