package dev.panzer.tessera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import uniffi.tessera.MarkdownStyle
import uniffi.tessera.markdownContinueList
import uniffi.tessera.markdownHighlights

data class MarkdownColors(val marker: Color, val link: Color, val muted: Color, val rule: Color, val code: Color)

class MarkdownHighlighting(private val colors: MarkdownColors) : VisualTransformation {
    private var source: AnnotatedString? = null
    private var styled = AnnotatedString("")

    override fun filter(text: AnnotatedString): TransformedText {
        if (text != source) {
            styled = highlighted(text)
            source = text
        }
        return TransformedText(styled, OffsetMapping.Identity)
    }

    private fun highlighted(text: AnnotatedString): AnnotatedString {
        val highlights = markdownHighlights(text.text)
        if (highlights.isEmpty()) return text
        return buildAnnotatedString {
            append(text)
            highlights.forEach { addStyle(style(it.style), it.start.toInt(), it.end.toInt()) }
        }
    }

    private fun style(style: MarkdownStyle): SpanStyle = when (style) {
        MarkdownStyle.MARKER -> SpanStyle(color = colors.marker)
        MarkdownStyle.HEADING -> SpanStyle(fontWeight = FontWeight.SemiBold)
        MarkdownStyle.BOLD -> SpanStyle(fontWeight = FontWeight.Bold)
        MarkdownStyle.ITALIC -> SpanStyle(fontStyle = FontStyle.Italic)
        MarkdownStyle.STRIKE -> SpanStyle(textDecoration = TextDecoration.LineThrough)
        MarkdownStyle.CODE -> SpanStyle(fontFamily = Mono, background = colors.code)
        MarkdownStyle.LINK -> SpanStyle(color = colors.link, textDecoration = TextDecoration.Underline)
        MarkdownStyle.URL -> SpanStyle(color = colors.muted)
        MarkdownStyle.TASK -> SpanStyle(color = colors.link, fontWeight = FontWeight.SemiBold)
        MarkdownStyle.RULE -> SpanStyle(color = colors.rule)
        MarkdownStyle.QUOTE -> SpanStyle(color = colors.muted)
        MarkdownStyle.TABLE_HEADER -> SpanStyle(fontWeight = FontWeight.SemiBold)
    }
}

@Composable
fun rememberMarkdownHighlighting(): VisualTransformation {
    val colors = MarkdownColors(marker = Palette.steel, link = Palette.accent, muted = Palette.muted, rule = Palette.faint, code = Palette.outline)
    return remember(colors) { MarkdownHighlighting(colors) }
}

fun continueMarkdownList(before: TextFieldValue, after: TextFieldValue): TextFieldValue? {
    val start = before.selection.min
    val end = before.selection.max
    if (after.selection != TextRange(start + 1) || after.text.length != before.text.length - (end - start) + 1) return null
    if (after.text[start] != '\n' || !after.text.startsWith(before.text.substring(0, start)) || !after.text.endsWith(before.text.substring(end))) return null
    val edit = markdownContinueList(before.text.removeRange(start, end), start.toUInt()) ?: return null
    return TextFieldValue(edit.text, TextRange(edit.cursor.toInt()))
}
