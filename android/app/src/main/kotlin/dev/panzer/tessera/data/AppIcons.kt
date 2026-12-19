package dev.panzer.tessera.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.Drawable
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.createBitmap
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Draws installed app icons, including all layers of an adaptive icon, into one tile. */
object AppIcons {
    const val SIZE = 192
    private val memory = LruCache<String, Bitmap>(128)

    suspend fun icon(context: Context, packageName: String, size: Int = 128): ImageBitmap? =
        load(context, packageName, size)?.asImageBitmap()

    suspend fun load(context: Context, packageName: String, size: Int = SIZE): Bitmap? {
        val key = "$packageName@$size"
        memory.get(key)?.let { return it }
        val bitmap = withContext(Dispatchers.IO) {
            runCatching { render(context.packageManager.getApplicationIcon(packageName), size) }.getOrNull()
        } ?: return null
        memory.put(key, bitmap)
        return bitmap
    }

    fun clear() {
        memory.evictAll()
    }

    fun render(drawable: Drawable, size: Int, rounded: Boolean = true): Bitmap {
        val composed = if (drawable is AdaptiveIconDrawable) {
            composeLayers(drawable.background, drawable.foreground, drawable.monochrome, size)
        } else {
            createBitmap(size, size, Bitmap.Config.ARGB_8888).also { output ->
                val canvas = Canvas(output)
                val width = drawable.intrinsicWidth.takeIf { it > 0 } ?: size
                val height = drawable.intrinsicHeight.takeIf { it > 0 } ?: size
                val scale = minOf(size.toFloat() / width, size.toFloat() / height)
                val drawnWidth = (width * scale).roundToInt().coerceIn(1, size)
                val drawnHeight = (height * scale).roundToInt().coerceIn(1, size)
                val left = (size - drawnWidth) / 2
                val top = (size - drawnHeight) / 2
                drawable.setBounds(left, top, left + drawnWidth, top + drawnHeight)
                drawable.draw(canvas)
            }
        }
        return if (rounded) rounded(composed) else composed
    }

    fun composeLayers(
        background: Drawable?,
        foreground: Drawable?,
        monochrome: Drawable?,
        size: Int = SIZE,
    ): Bitmap {
        val output = createBitmap(size, size, Bitmap.Config.ARGB_8888)
        composeAdaptive(output, background, foreground, monochrome)
        return output
    }

    /**
     * Adaptive icons have a 108dp canvas whose visible mask is the central 72dp. Draw the
     * background, foreground and monochrome layers at that crop; fall back to the monochrome
     * layer when the foreground is empty or transparent, and to a full background artwork
     * when an app (like Vanadium) puts its mark in the background instead.
     */
    private fun composeAdaptive(output: Bitmap, background: Drawable?, foreground: Drawable?, monochrome: Drawable?) {
        val size = output.width
        val over = size / 4
        val bounds = Rect(-over, -over, size + over, size + over)
        val base = createBitmap(size, size, Bitmap.Config.ARGB_8888)
        background?.let { drawLayer(Canvas(base), it, bounds) }
        val mark = createBitmap(size, size, Bitmap.Config.ARGB_8888)
        foreground?.let { drawLayer(Canvas(mark), it, bounds) }
        val canvas = Canvas(output)
        if (hasVisiblePixels(mark)) {
            canvas.drawBitmap(base, 0f, 0f, null)
            canvas.drawBitmap(mark, 0f, 0f, null)
        } else if (hasBackgroundArtwork(base)) {
            canvas.drawBitmap(base, 0f, 0f, null)
        } else {
            canvas.drawBitmap(base, 0f, 0f, null)
            monochrome?.let { layer ->
                val symbol = createBitmap(size, size, Bitmap.Config.ARGB_8888)
                drawLayer(Canvas(symbol), layer, bounds, contrastTint(base))
                canvas.drawBitmap(symbol, 0f, 0f, null)
            }
        }
    }

    private fun drawLayer(canvas: Canvas, layer: Drawable, bounds: Rect, tint: Int? = null) {
        layer.setBounds(bounds)
        if (tint != null) layer.setColorFilter(PorterDuffColorFilter(tint, PorterDuff.Mode.SRC_IN))
        try {
            layer.draw(canvas)
        } finally {
            if (tint != null) layer.clearColorFilter()
        }
    }

    private fun hasVisiblePixels(bitmap: Bitmap): Boolean {
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        return pixels.any { (it ushr 24) > 8 }
    }

    private fun hasBackgroundArtwork(bitmap: Bitmap): Boolean {
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        val first = pixels.firstOrNull { (it ushr 24) > 8 } ?: return false
        for (pixel in pixels) {
            val alpha = (pixel ushr 24) - (first ushr 24)
            val red = ((pixel shr 16) and 0xFF) - ((first shr 16) and 0xFF)
            val green = ((pixel shr 8) and 0xFF) - ((first shr 8) and 0xFF)
            val blue = (pixel and 0xFF) - (first and 0xFF)
            if (kotlin.math.abs(alpha) > 8 || kotlin.math.abs(red) > 8 || kotlin.math.abs(green) > 8 || kotlin.math.abs(blue) > 8) {
                return true
            }
        }
        return false
    }

    private fun contrastTint(base: Bitmap): Int {
        val pixels = IntArray(base.width * base.height)
        base.getPixels(pixels, 0, base.width, 0, 0, base.width, base.height)
        var luminance = 0f
        var count = 0
        for (pixel in pixels) {
            if ((pixel ushr 24) <= 8) continue
            val red = ((pixel shr 16) and 0xFF) / 255f
            val green = ((pixel shr 8) and 0xFF) / 255f
            val blue = (pixel and 0xFF) / 255f
            luminance += 0.299f * red + 0.587f * green + 0.114f * blue
            count++
        }
        return if (count > 0 && luminance / count > 0.5f) Color.rgb(33, 33, 33) else Color.WHITE
    }

    fun rounded(source: Bitmap, outputSize: Int = source.width): Bitmap {
        val side = outputSize.toFloat()
        val output = createBitmap(outputSize, outputSize, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(output)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
            shader = BitmapShader(source, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
        }
        val radius = side * 0.28f
        canvas.drawRoundRect(RectF(0f, 0f, side, side), radius, radius, paint)
        return output
    }
}
