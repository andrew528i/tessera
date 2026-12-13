package dev.panzer.tessera.data

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import kotlin.math.abs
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
    private const val LIGHT_TILE = Color.WHITE
    private const val DARK_TILE = 0xFF1C1F23.toInt()

    fun tile(source: Bitmap): Bitmap {
        val width = source.width
        val height = source.height
        val pixels = IntArray(width * height).also { source.getPixels(it, 0, width, 0, 0, width, height) }
        val whole = Rect(0, 0, width, height)
        var background = edge(pixels, width, whole)
        var glyph = bounds(pixels, width, whole, background) ?: whole
        val large = glyph.width() >= width * BLOCK_SHARE && glyph.height() >= height * BLOCK_SHARE
        val sides = sides(pixels, width, glyph)
        val opaqueSides = sides.all { Color.alpha(it) >= OPAQUE }
        var share = GLYPH_SHARE
        if (background == null && large && opaqueSides) {
            background = average(sides)
            share = 1f
        } else if (large && opaqueSides && sides.all { near(it, sides.first()) } && (background == null || near(background, Color.WHITE))) {
            val block = average(sides)
            if (background == null || !near(block, background)) {
                background = block
                glyph = bounds(pixels, width, glyph, block) ?: glyph
            }
        }
        val fill = background ?: if (dark(pixels, width, glyph)) LIGHT_TILE else DARK_TILE
        return Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888).also { tile ->
            val canvas = Canvas(tile)
            canvas.drawColor(fill)
            val scale = SIZE * share / max(glyph.width(), glyph.height())
            val drawnWidth = glyph.width() * scale
            val drawnHeight = glyph.height() * scale
            val left = (SIZE - drawnWidth) / 2
            val top = (SIZE - drawnHeight) / 2
            canvas.drawBitmap(source, glyph, RectF(left, top, left + drawnWidth, top + drawnHeight), Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        }
    }

    private fun edge(pixels: IntArray, width: Int, area: Rect): Int? {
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
        if (samples.any { !near(it, first) }) return null
        return average(samples)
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

    private fun average(samples: List<Int>): Int = Color.rgb(
        samples.sumOf { Color.red(it) } / samples.size,
        samples.sumOf { Color.green(it) } / samples.size,
        samples.sumOf { Color.blue(it) } / samples.size,
    )

    private fun bounds(pixels: IntArray, width: Int, area: Rect, background: Int?): Rect? {
        var left = Int.MAX_VALUE
        var top = Int.MAX_VALUE
        var right = Int.MIN_VALUE
        var bottom = Int.MIN_VALUE
        for (y in area.top until area.bottom) {
            for (x in area.left until area.right) {
                val pixel = pixels[y * width + x]
                if (Color.alpha(pixel) < VISIBLE || (background != null && near(pixel, background))) continue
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
                total += (Color.red(pixel) * 299 + Color.green(pixel) * 587 + Color.blue(pixel) * 114) / 1000
                count++
            }
        }
        return count == 0 || total / count < DARK_LUMINANCE
    }

    private fun near(first: Int, second: Int): Boolean =
        abs(Color.red(first) - Color.red(second)) + abs(Color.green(first) - Color.green(second)) + abs(Color.blue(first) - Color.blue(second)) <= SAME_COLOR
}
