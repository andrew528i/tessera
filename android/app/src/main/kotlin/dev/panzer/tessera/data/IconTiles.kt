package dev.panzer.tessera.data

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.roundToInt

object IconTiles {
    const val SIZE = 192
    private const val GLYPH_SHARE = 0.62f
    private const val SAME_COLOR = 60
    private const val OPAQUE = 200
    private const val VISIBLE = 32
    private const val INSET_SHARE = 0.06f
    private const val SIDE_INSET_SHARE = 0.1f
    private const val BLOCK_SHARE = 0.6f
    private const val DARK_LUMINANCE = 110
    private const val SATURATED = 0.25f
    private const val ONE_HUE = 60f
    private const val HUE_BINS = 36
    private const val HUE_SHARE = 5
    private const val SAMPLES = 48
    private const val PLATE_SHADE = 90
    private const val CRISP_SCALE = 2f
    private const val LIGHT_TILE = Color.WHITE
    private const val DARK_TILE = 0xFF1C1F23.toInt()

    fun tile(source: Bitmap): Bitmap {
        val width = source.width
        val height = source.height
        val pixels = IntArray(width * height).also { source.getPixels(it, 0, width, 0, 0, width, height) }
        val whole = Rect(0, 0, width, height)
        val clearCorners = Color.alpha(pixels[0]) < VISIBLE
        var background = edge(pixels, width, whole, false) ?: if (clearCorners) edge(pixels, width, whole, true) else null
        val plate = clearCorners && background != null && grey(background)
        var glyph = bounds(pixels, width, whole, background, plate) ?: whole
        val large = glyph.width() >= width * BLOCK_SHARE && glyph.height() >= height * BLOCK_SHARE
        val sides = sides(pixels, width, glyph)
        val opaqueSides = sides.all { Color.alpha(it) >= OPAQUE }
        var share = GLYPH_SHARE
        if (background == null && large && opaqueSides && hueSpread(sides) <= ONE_HUE) {
            background = average(sides)
            share = 1f
        } else if (large && opaqueSides && sides.all { near(it, sides.first()) } && (background == null || near(background, Color.WHITE))) {
            val block = average(sides)
            if (background == null || !near(block, background)) {
                background = block
                glyph = bounds(pixels, width, glyph, block, false) ?: glyph
            }
        }
        val fill = background ?: if (dark(pixels, width, glyph) || hueSpread(visible(pixels, width, glyph)) > ONE_HUE) LIGHT_TILE else DARK_TILE
        return Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888).also { tile ->
            val canvas = Canvas(tile)
            canvas.drawColor(fill)
            val fitted = SIZE * share / max(glyph.width(), glyph.height())
            val pixelated = share < 1f && fitted >= CRISP_SCALE
            val scale = if (pixelated) floor(fitted) else fitted
            val drawnWidth = glyph.width() * scale
            val drawnHeight = glyph.height() * scale
            val left = if (pixelated) floor((SIZE - drawnWidth) / 2) else (SIZE - drawnWidth) / 2
            val top = if (pixelated) floor((SIZE - drawnHeight) / 2) else (SIZE - drawnHeight) / 2
            val paint = if (pixelated) Paint() else Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
            canvas.drawBitmap(source, glyph, RectF(left, top, left + drawnWidth, top + drawnHeight), paint)
        }
    }

    private fun edge(pixels: IntArray, width: Int, area: Rect, shaded: Boolean): Int? {
        val insetX = max(1, (area.width() * INSET_SHARE).roundToInt())
        val insetY = max(1, (area.height() * INSET_SHARE).roundToInt())
        val left = area.left + insetX
        val right = area.right - 1 - insetX
        val top = area.top + insetY
        val bottom = area.bottom - 1 - insetY
        if (left >= right || top >= bottom) return null
        val samples = listOf(0.25f, 0.5f, 0.75f).flatMap { share ->
            val x = (area.left + area.width() * share).toInt()
            val y = (area.top + area.height() * share).toInt()
            listOf(pixels[top * width + x], pixels[bottom * width + x], pixels[y * width + left], pixels[y * width + right])
        }
        if (samples.any { Color.alpha(it) < OPAQUE }) return null
        val first = samples.first()
        if (shaded) return samples.takeIf { it.all(::grey) && it.maxOf(::luminance) - it.minOf(::luminance) <= PLATE_SHADE }?.maxBy(::luminance)
        return if (samples.all { near(it, first) }) average(samples) else null
    }

    private fun sides(pixels: IntArray, width: Int, area: Rect): List<Int> {
        val insetX = max(1, (area.width() * SIDE_INSET_SHARE).roundToInt())
        val insetY = max(1, (area.height() * SIDE_INSET_SHARE).roundToInt())
        val middleX = area.left + area.width() / 2
        val middleY = area.top + area.height() / 2
        return listOf(
            pixels[(area.top + insetY) * width + middleX],
            pixels[(area.bottom - 1 - insetY) * width + middleX],
            pixels[middleY * width + area.left + insetX],
            pixels[middleY * width + area.right - 1 - insetX],
        )
    }

    private fun hueSpread(colors: List<Int>): Float {
        val bins = IntArray(HUE_BINS)
        colors.forEach { color ->
            val hsv = FloatArray(3).also { Color.colorToHSV(color, it) }
            if (hsv[1] >= SATURATED && hsv[2] >= SATURATED) bins[(hsv[0] / 360f * HUE_BINS).toInt().coerceIn(0, HUE_BINS - 1)]++
        }
        val enough = max(1, bins.sum() * HUE_SHARE / 100)
        val used = bins.indices.filter { bins[it] >= enough }
        if (used.size < 2) return 0f
        val gaps = used.zipWithNext { first, second -> second - first } + (used.first() + HUE_BINS - used.last())
        return (HUE_BINS - gaps.max()) * 360f / HUE_BINS
    }

    private fun visible(pixels: IntArray, width: Int, area: Rect): List<Int> {
        val step = max(1, max(area.width(), area.height()) / SAMPLES)
        return (area.top until area.bottom step step).flatMap { y ->
            (area.left until area.right step step).map { x -> pixels[y * width + x] }
        }.filter { Color.alpha(it) >= OPAQUE }
    }

    private fun average(samples: List<Int>): Int = Color.rgb(
        samples.sumOf { Color.red(it) } / samples.size,
        samples.sumOf { Color.green(it) } / samples.size,
        samples.sumOf { Color.blue(it) } / samples.size,
    )

    private fun bounds(pixels: IntArray, width: Int, area: Rect, background: Int?, shaded: Boolean): Rect? {
        var left = Int.MAX_VALUE
        var top = Int.MAX_VALUE
        var right = Int.MIN_VALUE
        var bottom = Int.MIN_VALUE
        for (y in area.top until area.bottom) {
            for (x in area.left until area.right) {
                val pixel = pixels[y * width + x]
                if (Color.alpha(pixel) < VISIBLE || (background != null && (near(pixel, background) || (shaded && shade(pixel, background))))) continue
                if (x < left) left = x
                if (x > right) right = x
                if (y < top) top = y
                if (y > bottom) bottom = y
            }
        }
        return if (right < left) null else Rect(left, top, right + 1, bottom + 1)
    }

    private fun dark(pixels: IntArray, width: Int, area: Rect): Boolean {
        var total = 0L
        var count = 0
        for (y in area.top until area.bottom) {
            for (x in area.left until area.right) {
                val pixel = pixels[y * width + x]
                if (Color.alpha(pixel) < VISIBLE) continue
                total += luminance(pixel)
                count++
            }
        }
        return count == 0 || total / count < DARK_LUMINANCE
    }

    private fun grey(color: Int): Boolean = FloatArray(3).also { Color.colorToHSV(color, it) }[1] < SATURATED

    private fun shade(pixel: Int, plate: Int): Boolean = grey(pixel) && abs(luminance(pixel) - luminance(plate)) <= PLATE_SHADE

    private fun luminance(color: Int): Int = (Color.red(color) * 299 + Color.green(color) * 587 + Color.blue(color) * 114) / 1000

    private fun near(first: Int, second: Int): Boolean =
        abs(Color.red(first) - Color.red(second)) + abs(Color.green(first) - Color.green(second)) + abs(Color.blue(first) - Color.blue(second)) <= SAME_COLOR
}
