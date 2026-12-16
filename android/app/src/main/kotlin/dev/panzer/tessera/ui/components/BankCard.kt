package dev.panzer.tessera.ui.components

import android.graphics.Bitmap
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Contactless
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.panzer.tessera.R
import dev.panzer.tessera.ui.CARD_CVV
import dev.panzer.tessera.ui.CARD_EXPIRY
import dev.panzer.tessera.ui.CARD_HOLDER
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.CARD_PIN
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import uniffi.tessera.CardNetwork
import uniffi.tessera.cardNetwork
import uniffi.tessera.maskedValue
import uniffi.tessera.shownValue

private const val CARD_RATIO = 1.586f
private const val SAMPLE = 24
private val Ink = Color.White
private val Faded = Color.White.copy(alpha = 0.7f)

@Composable
fun BankCard(
    title: String,
    websites: List<String>,
    values: Map<String, String>,
    back: Boolean,
    onTurn: () -> Unit,
    onCopy: (name: String, value: String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val number = values[CARD_NUMBER].orEmpty()
    val network = remember(number) { cardNetwork(number) }
    val icon = rememberWebsiteIcon(websites)
    val colors = remember(icon, network, title) { icon?.let(::dominant)?.let(::cardColors) ?: network?.colors() ?: cardColors(Palette.tile(title)) }
    val turn by animateFloatAsState(if (back) 180f else 0f, tween(450), label = "turn")
    Box(
        modifier
            .fillMaxWidth()
            .aspectRatio(CARD_RATIO)
            .graphicsLayer {
                rotationY = turn
                cameraDistance = 14f * density
            }
            .clip(RoundedCornerShape(18.dp))
            .background(Brush.linearGradient(colors))
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onTurn)
            .testTag(if (back) "cardBack" else "cardFront"),
    ) {
        if (turn <= 90f) {
            Front(title, network, values, onCopy)
        } else {
            Box(Modifier.fillMaxSize().graphicsLayer { rotationY = 180f }) {
                Back(values, onCopy)
            }
        }
    }
}

@Composable
private fun Front(title: String, network: CardNetwork?, values: Map<String, String>, onCopy: (String, String) -> Unit) {
    var shown by rememberSaveable { mutableStateOf(false) }
    val number = values[CARD_NUMBER]
    Column(Modifier.fillMaxSize().padding(start = 20.dp, end = 8.dp, top = 18.dp, bottom = 14.dp), verticalArrangement = Arrangement.SpaceBetween) {
        Row(Modifier.padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = Ink, maxLines = 1, modifier = Modifier.weight(1f))
            Text(network.label(), color = Ink, fontSize = 18.sp, fontWeight = FontWeight.Black, fontStyle = FontStyle.Italic, modifier = Modifier.padding(start = 8.dp))
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Chip()
            Spacer(Modifier.width(12.dp))
            Icon(Icons.Rounded.Contactless, contentDescription = null, tint = Faded, modifier = Modifier.size(26.dp))
        }
        if (number != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    if (shown) shownValue(CARD_NUMBER, number) else maskedValue(CARD_NUMBER, number),
                    color = Ink,
                    fontFamily = Mono,
                    fontSize = 20.sp,
                    letterSpacing = 1.sp,
                    maxLines = 1,
                    modifier = Modifier.weight(1f).clickable { onCopy(CARD_NUMBER, number) }.testTag("card:$CARD_NUMBER"),
                )
                Reveal(shown, "cardReveal") { shown = !shown }
            }
        }
        Row(Modifier.padding(end = 12.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            values[CARD_HOLDER]?.let { Labeled(stringResource(R.string.field_card_holder), it.uppercase(), Modifier.weight(1f)) { onCopy(CARD_HOLDER, it) } }
            values[CARD_EXPIRY]?.let { Labeled(stringResource(R.string.card_expires), shownValue(CARD_EXPIRY, it), tag = "card:$CARD_EXPIRY") { onCopy(CARD_EXPIRY, it) } }
        }
    }
}

@Composable
private fun Back(values: Map<String, String>, onCopy: (String, String) -> Unit) {
    var shown by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().padding(top = 22.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Box(Modifier.fillMaxWidth().height(40.dp).background(Color.Black.copy(alpha = 0.8f)))
        values[CARD_CVV]?.let { cvv ->
            Row(Modifier.padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(
                    Modifier
                        .weight(1f)
                        .height(40.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(Color(0xFFF3F1EA))
                        .clickable { onCopy(CARD_CVV, cvv) }
                        .padding(horizontal = 12.dp)
                        .testTag("card:$CARD_CVV"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.field_card_cvv), color = Color(0xFF6B6B6B), fontSize = 11.sp, letterSpacing = 1.sp, modifier = Modifier.weight(1f))
                    Text(if (shown) cvv else maskedValue(CARD_CVV, cvv), color = Color(0xFF1A1A1A), fontFamily = Mono, fontSize = 18.sp, fontStyle = FontStyle.Italic)
                }
                Reveal(shown, "cardRevealBack") { shown = !shown }
            }
        }
        values[CARD_PIN]?.let { pin ->
            Labeled(stringResource(R.string.field_card_pin), if (shown) pin else maskedValue(CARD_PIN, pin), Modifier.padding(horizontal = 20.dp), tag = "card:$CARD_PIN") { onCopy(CARD_PIN, pin) }
        }
    }
}

@Composable
private fun Reveal(shown: Boolean, tag: String, onClick: () -> Unit) {
    IconAction(
        if (shown) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
        stringResource(if (shown) R.string.generated_hide else R.string.generated_show),
        onClick,
        tint = Faded,
        tag = tag,
    )
}

@Composable
private fun Chip() {
    Canvas(Modifier.size(width = 46.dp, height = 36.dp)) {
        val stroke = 1.dp.toPx()
        val groove = Color(0xFF7A5A1C).copy(alpha = 0.75f)
        val left = size.width * 0.34f
        val right = size.width * 0.66f
        val top = size.height * 0.24f
        val bottom = size.height * 0.76f
        drawRoundRect(Brush.linearGradient(listOf(Color(0xFFF1DCA5), Color(0xFFC9A04D), Color(0xFFE4C77F))), cornerRadius = CornerRadius(7.dp.toPx()))
        drawRoundRect(groove, topLeft = Offset(left, top), size = Size(right - left, bottom - top), cornerRadius = CornerRadius(3.dp.toPx()), style = Stroke(stroke))
        listOf(size.height / 3, size.height * 2 / 3).forEach { y ->
            drawLine(groove, Offset(0f, y), Offset(left, y), stroke)
            drawLine(groove, Offset(right, y), Offset(size.width, y), stroke)
        }
        drawLine(groove, Offset(size.width / 2, 0f), Offset(size.width / 2, top), stroke)
        drawLine(groove, Offset(size.width / 2, bottom), Offset(size.width / 2, size.height), stroke)
    }
}

@Composable
private fun Labeled(label: String, value: String, modifier: Modifier = Modifier, tag: String = "", onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick).padding(vertical = 4.dp).testTag(tag)) {
        Text(label.uppercase(), color = Faded, fontSize = 10.sp, letterSpacing = 1.sp, maxLines = 1)
        Text(value, color = Ink, fontFamily = Mono, fontSize = 16.sp, maxLines = 1)
    }
}

private fun dominant(icon: ImageBitmap): Color? {
    val small = Bitmap.createScaledBitmap(icon.asAndroidBitmap().copy(Bitmap.Config.ARGB_8888, false), SAMPLE, SAMPLE, true)
    val pixels = IntArray(SAMPLE * SAMPLE).also { small.getPixels(it, 0, SAMPLE, 0, 0, SAMPLE, SAMPLE) }
    val hsv = FloatArray(3)
    var x = 0.0
    var y = 0.0
    var weight = 0.0
    var saturation = 0.0
    for (pixel in pixels) {
        if (android.graphics.Color.alpha(pixel) < 200) continue
        android.graphics.Color.colorToHSV(pixel, hsv)
        if (hsv[1] < 0.2f || hsv[2] < 0.15f) continue
        val strength = (hsv[1] * hsv[2]).toDouble()
        val angle = Math.toRadians(hsv[0].toDouble())
        x += kotlin.math.cos(angle) * strength
        y += kotlin.math.sin(angle) * strength
        saturation += hsv[1] * strength
        weight += strength
    }
    if (weight == 0.0) return null
    val hue = ((Math.toDegrees(kotlin.math.atan2(y, x)) + 360) % 360).toFloat()
    return Color(android.graphics.Color.HSVToColor(floatArrayOf(hue, (saturation / weight).toFloat(), 1f)))
}

private fun cardColors(base: Color): List<Color> {
    val hsv = FloatArray(3).also { android.graphics.Color.colorToHSV(base.toArgb(), it) }
    val saturation = hsv[1].coerceAtMost(0.55f)
    return listOf(
        Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], saturation, 0.26f))),
        Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], saturation * 0.85f, 0.44f))),
    )
}

private fun CardNetwork?.label(): String = when (this) {
    CardNetwork.VISA -> "VISA"
    CardNetwork.MASTERCARD -> "Mastercard"
    CardNetwork.AMEX -> "AMEX"
    CardNetwork.MIR -> "МИР"
    CardNetwork.UNION_PAY -> "UnionPay"
    CardNetwork.JCB -> "JCB"
    CardNetwork.DISCOVER -> "DISCOVER"
    CardNetwork.DINERS -> "Diners Club"
    CardNetwork.MAESTRO -> "Maestro"
    null -> ""
}

private fun CardNetwork.colors(): List<Color> = when (this) {
    CardNetwork.VISA -> listOf(Color(0xFF1A2A6C), Color(0xFF2F55C4))
    CardNetwork.MASTERCARD -> listOf(Color(0xFF2A1A12), Color(0xFFB4501E))
    CardNetwork.AMEX -> listOf(Color(0xFF0E4F5E), Color(0xFF2B8DA3))
    CardNetwork.MIR -> listOf(Color(0xFF0E4A30), Color(0xFF2E8B57))
    CardNetwork.UNION_PAY -> listOf(Color(0xFF4F0E19), Color(0xFFB02A37))
    CardNetwork.JCB -> listOf(Color(0xFF0B3A2C), Color(0xFF1F7A5C))
    CardNetwork.DISCOVER -> listOf(Color(0xFF3F230A), Color(0xFFCF7A28))
    CardNetwork.DINERS -> listOf(Color(0xFF1B232C), Color(0xFF52606D))
    CardNetwork.MAESTRO -> listOf(Color(0xFF1C2850), Color(0xFF7B2752))
}
