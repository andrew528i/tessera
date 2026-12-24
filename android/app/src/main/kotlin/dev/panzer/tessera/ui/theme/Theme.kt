package dev.panzer.tessera.ui.theme

import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.LocalActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

enum class ThemeMode(val key: String) {
    SYSTEM("system"),
    LIGHT("light"),
    DARK("dark"),
    ;

    companion object {
        val CHOICES = listOf(SYSTEM, LIGHT, DARK)

        fun of(stored: String?): ThemeMode = entries.firstOrNull { it.key == stored } ?: SYSTEM
    }
}

data class TesseraColors(
    val background: Color,
    val surface: Color,
    val raised: Color,
    val logoTile: Color,
    val logoBorder: Color,
    val outline: Color,
    val text: Color,
    val muted: Color,
    val faint: Color,
    val accent: Color,
    val accentPressed: Color,
    val selected: Color,
    val onSelected: Color,
    val danger: Color,
    val success: Color,
    val synced: Color,
    val warning: Color,
    val violet: Color,
    val teal: Color,
    val coral: Color,
    val steel: Color,
    val changed: Color,
)

val DarkColors = TesseraColors(
    background = Color(0xFF0B0C0E),
    surface = Color(0xFF141619),
    raised = Color(0xFF1C1F23),
    logoTile = Color(0xFFF2F3F5),
    logoBorder = Color(0xFF474E59),
    outline = Color(0xFF282C32),
    text = Color(0xFFEDEFF2),
    muted = Color(0xFF8C919A),
    faint = Color(0xFF666C76),
    accent = Color(0xFF3D8BFD),
    accentPressed = Color(0xFF2F72D9),
    selected = Color(0xFFEDEFF2),
    onSelected = Color(0xFF0B0C0E),
    danger = Color(0xFFF05252),
    success = Color(0xFF34C759),
    synced = Color(0xFF6FC28B),
    warning = Color(0xFFF5B544),
    violet = Color(0xFFB794F6),
    teal = Color(0xFF4FC1C9),
    coral = Color(0xFFF2876B),
    steel = Color(0xFF9BB0C9),
    changed = Color(0x243D8BFD),
)

val LightColors = TesseraColors(
    background = Color(0xFFF4F5F7),
    surface = Color(0xFFFFFFFF),
    raised = Color(0xFFEDEFF2),
    logoTile = Color(0xFFF2F3F5),
    logoBorder = Color(0xFFC5CBD3),
    outline = Color(0xFFDDE0E5),
    text = Color(0xFF16181B),
    muted = Color(0xFF626873),
    faint = Color(0xFF6F7580),
    accent = Color(0xFF2F6FEB),
    accentPressed = Color(0xFF2459C9),
    selected = Color(0xFF16181B),
    onSelected = Color(0xFFFFFFFF),
    danger = Color(0xFFC42F2F),
    success = Color(0xFF1F9D4D),
    synced = Color(0xFF2A8A52),
    warning = Color(0xFF965F00),
    violet = Color(0xFF7B4FD1),
    teal = Color(0xFF16858D),
    coral = Color(0xFFCC583A),
    steel = Color(0xFF4C6B8A),
    changed = Color(0x1A2F6FEB),
)

val LocalTesseraColors = staticCompositionLocalOf { DarkColors }

object Palette {
    val background: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.background
    val surface: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.surface
    val raised: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.raised
    val logoTile: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.logoTile
    val logoBorder: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.logoBorder
    val outline: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.outline
    val text: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.text
    val muted: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.muted
    val faint: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.faint
    val accent: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.accent
    val accentPressed: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.accentPressed
    val selected: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.selected
    val onSelected: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.onSelected
    val danger: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.danger
    val success: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.success
    val synced: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.synced
    val warning: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.warning
    val violet: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.violet
    val teal: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.teal
    val coral: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.coral
    val steel: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.steel
    val changed: Color @Composable @ReadOnlyComposable get() = LocalTesseraColors.current.changed
    val letter: Color = Color(0xFFEDEFF2)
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

val ChoiceShape = RoundedCornerShape(8.dp)

val TagShape = RoundedCornerShape(6.dp)

private fun scheme(colors: TesseraColors, dark: Boolean) = if (dark) darkColorScheme(
    primary = colors.accent,
    onPrimary = Color.White,
    primaryContainer = colors.accentPressed,
    onPrimaryContainer = Color.White,
    secondary = colors.text,
    onSecondary = colors.background,
    background = colors.background,
    onBackground = colors.text,
    surface = colors.surface,
    onSurface = colors.text,
    surfaceVariant = colors.raised,
    onSurfaceVariant = colors.muted,
    surfaceContainer = colors.surface,
    surfaceContainerHigh = colors.raised,
    surfaceContainerHighest = colors.raised,
    surfaceContainerLow = colors.surface,
    surfaceContainerLowest = colors.background,
    outline = colors.outline,
    outlineVariant = colors.outline,
    error = colors.danger,
    onError = Color.White,
) else lightColorScheme(
    primary = colors.accent,
    onPrimary = Color.White,
    primaryContainer = colors.accentPressed,
    onPrimaryContainer = Color.White,
    secondary = colors.text,
    onSecondary = colors.background,
    background = colors.background,
    onBackground = colors.text,
    surface = colors.surface,
    onSurface = colors.text,
    surfaceVariant = colors.raised,
    onSurfaceVariant = colors.muted,
    surfaceContainer = colors.surface,
    surfaceContainerHigh = colors.raised,
    surfaceContainerHighest = colors.raised,
    surfaceContainerLow = colors.surface,
    surfaceContainerLowest = colors.background,
    outline = colors.outline,
    outlineVariant = colors.outline,
    error = colors.danger,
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
fun TesseraTheme(mode: ThemeMode = ThemeMode.SYSTEM, content: @Composable () -> Unit) {
    val dark = when (mode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    val colors = if (dark) DarkColors else LightColors
    val activity = LocalActivity.current as? ComponentActivity
    LaunchedEffect(activity, dark) {
        val bars = if (dark) SystemBarStyle.dark(android.graphics.Color.TRANSPARENT) else SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
        activity?.enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
    }
    CompositionLocalProvider(LocalTesseraColors provides colors) {
        MaterialTheme(colorScheme = scheme(colors, dark), typography = typography, shapes = shapes, content = content)
    }
}
