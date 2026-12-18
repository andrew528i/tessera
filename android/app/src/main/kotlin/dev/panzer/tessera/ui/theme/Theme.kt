package dev.panzer.tessera.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

object Palette {
    val background = Color(0xFF0B0C0E)
    val surface = Color(0xFF141619)
    val raised = Color(0xFF1C1F23)
    val logoTile = raised
    val outline = Color(0xFF282C32)
    val text = Color(0xFFEDEFF2)
    val muted = Color(0xFF8C919A)
    val faint = Color(0xFF5D626B)
    val accent = Color(0xFF3D8BFD)
    val accentPressed = Color(0xFF2F72D9)
    val selected = Color(0xFFEDEFF2)
    val onSelected = Color(0xFF0B0C0E)
    val danger = Color(0xFFF05252)
    val success = Color(0xFF34C759)
    val synced = Color(0xFF6FC28B)
    val warning = Color(0xFFF5B544)
    val violet = Color(0xFFB794F6)
    val teal = Color(0xFF4FC1C9)
    val coral = Color(0xFFF2876B)
    val steel = Color(0xFF9BB0C9)
    val tiles = listOf(
        Color(0xFF4A6178),
        Color(0xFF4F6B5C),
        Color(0xFF7A5C45),
        Color(0xFF746843),
        Color(0xFF46696E),
        Color(0xFF5F6670),
        Color(0xFF6E504A),
        Color(0xFF56664A),
        Color(0xFF3F5A73),
        Color(0xFF6B6250),
    )

    fun tile(title: String): Color = tiles[Math.floorMod(title.trim().lowercase().hashCode(), tiles.size)]
}

val Mono = FontFamily.Monospace

private val colors = darkColorScheme(
    primary = Palette.accent,
    onPrimary = Color.White,
    primaryContainer = Palette.accentPressed,
    onPrimaryContainer = Color.White,
    secondary = Palette.text,
    onSecondary = Palette.background,
    background = Palette.background,
    onBackground = Palette.text,
    surface = Palette.surface,
    onSurface = Palette.text,
    surfaceVariant = Palette.raised,
    onSurfaceVariant = Palette.muted,
    surfaceContainer = Palette.surface,
    surfaceContainerHigh = Palette.raised,
    surfaceContainerHighest = Palette.raised,
    surfaceContainerLow = Palette.surface,
    surfaceContainerLowest = Palette.background,
    outline = Palette.outline,
    outlineVariant = Palette.outline,
    error = Palette.danger,
    onError = Color.White,
)

private val typography = Typography(
    displaySmall = TextStyle(fontSize = 34.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp),
    headlineMedium = TextStyle(fontSize = 28.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp),
    titleLarge = TextStyle(fontSize = 22.sp, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.SemiBold),
    bodyLarge = TextStyle(fontSize = 17.sp),
    bodyMedium = TextStyle(fontSize = 15.sp),
    labelLarge = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.4.sp),
    labelSmall = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.6.sp),
)

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(10.dp),
    small = RoundedCornerShape(14.dp),
    medium = RoundedCornerShape(18.dp),
    large = RoundedCornerShape(24.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

@Composable
fun TesseraTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = colors, typography = typography, shapes = shapes, content = content)
}
