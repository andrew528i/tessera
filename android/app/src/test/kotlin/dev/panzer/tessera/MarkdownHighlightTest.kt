package dev.panzer.tessera

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.style.TextDecoration
import dev.panzer.tessera.ui.MarkdownColors
import dev.panzer.tessera.ui.MarkdownHighlighting
import dev.panzer.tessera.ui.theme.Mono
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownHighlightTest {
    private val colors = MarkdownColors(marker = Color(0xFF9BB0C9), link = Color(0xFF3D8BFD), muted = Color(0xFF8C919A), rule = Color(0xFF666C76), code = Color(0xFF282C32))

    private fun styles(text: AnnotatedString, part: String): List<SpanStyle> {
        val start = text.text.indexOf(part)
        assertTrue("$part is in the note", start >= 0)
        return text.spanStyles.filter { it.start <= start && it.end >= start + part.length }.map { it.item }
    }

    @Test
    fun theNoteKeepsItsTextAndEveryPositionWhileItIsStyled() {
        val note = "# Поездка 😀\n- [ ] Билеты **в Рим**\n`код` и [карта](https://maps.example.com)\n---\n> 日本語 *テスト*"
        val transformed = MarkdownHighlighting(colors).filter(AnnotatedString(note))
        assertEquals("only styling changes, never the text", note, transformed.text.text)
        assertSame("the caret, selection and IME composition map one to one", OffsetMapping.Identity, transformed.offsetMapping)
        val styled = transformed.text
        assertTrue(styles(styled, "#").any { it.color == colors.marker })
        assertTrue("a heading is heavier", styles(styled, "Поездка 😀").any { it.fontWeight == FontWeight.SemiBold })
        assertTrue("a task box stands out", styles(styled, "[ ]").any { it.color == colors.link && it.fontWeight == FontWeight.SemiBold })
        assertTrue("positions count UTF-16 units after an emoji", styles(styled, "в Рим").any { it.fontWeight == FontWeight.Bold })
        assertTrue(styles(styled, "**").any { it.color == colors.marker })
        assertTrue("code is monospace on a surface", styles(styled, "код").any { it.fontFamily == Mono && it.background == colors.code })
        assertTrue(styles(styled, "карта").any { it.color == colors.link && it.textDecoration == TextDecoration.Underline })
        assertTrue(styles(styled, "https://maps.example.com").any { it.color == colors.muted })
        assertTrue("a rule has its own colour", styles(styled, "---").any { it.color == colors.rule })
        assertTrue(styles(styled, "テスト").any { it.fontStyle == FontStyle.Italic })
        assertTrue("plain words keep the default style", styles(styled, "Билеты").isEmpty())
    }

    @Test
    fun typingEveryCharacterKeepsTheTextAndAValidStyling() {
        val note = "# Plan\n- [x] **Pack** the `bag`\n| A | B |\n|---|---|\n```\nfence"
        val highlighting = MarkdownHighlighting(colors)
        for (end in 1..note.length) {
            val typed = note.substring(0, end)
            val transformed = highlighting.filter(AnnotatedString(typed))
            assertEquals(typed, transformed.text.text)
            assertTrue("every style stays inside the text while typing $typed", transformed.text.spanStyles.all { it.start in 0 until it.end && it.end <= typed.length })
        }
    }

    @Test
    fun theSameTextIsStyledOnceAndAnExistingStyleIsKept() {
        val highlighting = MarkdownHighlighting(colors)
        val first = highlighting.filter(AnnotatedString("**a**")).text
        assertSame("recomposition with the same text reuses the styling", first, highlighting.filter(AnnotatedString("**a**")).text)
        val composing = AnnotatedString("**a** b", listOf(AnnotatedString.Range(SpanStyle(textDecoration = TextDecoration.Underline), 6, 7)))
        val kept = highlighting.filter(composing).text
        assertTrue("a style the field already carries stays", kept.spanStyles.any { it.start == 6 && it.item.textDecoration == TextDecoration.Underline })
        assertEquals("plain text is left alone", AnnotatedString("plain"), highlighting.filter(AnnotatedString("plain")).text)
    }
}
