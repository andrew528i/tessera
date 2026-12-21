package dev.panzer.tessera

import dev.panzer.tessera.ui.MarkdownBlock
import dev.panzer.tessera.ui.MarkdownItem
import dev.panzer.tessera.ui.MarkdownSpan
import dev.panzer.tessera.ui.markdownPlainText
import dev.panzer.tessera.ui.parseInline
import dev.panzer.tessera.ui.parseMarkdown
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownTest {
    @Test
    fun blocksAreRecognized() {
        val source = "# Title\n\n## Sub\n\nText with **bold**.\n\n- one\n- [x] done\n- [ ] todo\n\n1. first\n2. second\n\n> quoted\n\n```kotlin\nval x = 1\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n---"
        val blocks = parseMarkdown(source)
        assertEquals(9, blocks.size)
        assertEquals(MarkdownBlock.Heading(1, listOf(MarkdownSpan.Text("Title"))), blocks[0])
        assertEquals(MarkdownBlock.Heading(2, listOf(MarkdownSpan.Text("Sub"))), blocks[1])
        assertEquals(MarkdownBlock.Paragraph(listOf(MarkdownSpan.Text("Text with "), MarkdownSpan.Bold(listOf(MarkdownSpan.Text("bold"))), MarkdownSpan.Text("."))), blocks[2])
        val bullets = blocks[3] as MarkdownBlock.ListBlock
        assertTrue(!bullets.ordered)
        assertEquals(listOf(null, true, false), bullets.items.map { it.checked })
        assertEquals(listOf("one", "done", "todo"), bullets.items.map { (it.spans.single() as MarkdownSpan.Text).text })
        val ordered = blocks[4] as MarkdownBlock.ListBlock
        assertTrue(ordered.ordered)
        assertEquals(listOf("first", "second"), ordered.items.map { (it.spans.single() as MarkdownSpan.Text).text })
        assertEquals(MarkdownBlock.Quote(listOf(MarkdownSpan.Text("quoted"))), blocks[5])
        assertEquals(MarkdownBlock.CodeBlock("kotlin", "val x = 1"), blocks[6])
        val table = blocks[7] as MarkdownBlock.Table
        assertEquals(listOf("A", "B"), table.headers.map { (it.single() as MarkdownSpan.Text).text })
        assertEquals(listOf("1", "2"), table.rows.single().map { (it.single() as MarkdownSpan.Text).text })
        assertEquals(MarkdownBlock.Rule, blocks[8])
    }

    @Test
    fun inlineFormattingNestsAndUnclosedMarkersStayText() {
        assertEquals(
            listOf(
                MarkdownSpan.Bold(listOf(MarkdownSpan.Text("bold"))),
                MarkdownSpan.Text(" and "),
                MarkdownSpan.Italic(listOf(MarkdownSpan.Text("italic"))),
                MarkdownSpan.Text(" and "),
                MarkdownSpan.Code("code"),
                MarkdownSpan.Text(" and "),
                MarkdownSpan.Link(listOf(MarkdownSpan.Text("site")), "https://example.com"),
            ),
            parseInline("**bold** and *italic* and `code` and [site](https://example.com)"),
        )
        assertEquals(listOf(MarkdownSpan.Text("**open")), parseInline("**open"))
        assertEquals(listOf(MarkdownSpan.Text("snake_case_name")), parseInline("snake_case_name"))
        assertEquals(listOf(MarkdownSpan.Italic(listOf(MarkdownSpan.Text("in"))), MarkdownSpan.Text(" word")), parseInline("_in_ word"))
        assertEquals(listOf(MarkdownSpan.Strike(listOf(MarkdownSpan.Text("gone")))), parseInline("~~gone~~"))
        assertEquals(listOf(MarkdownSpan.Text("*")), parseInline("\\*"))
    }

    @Test
    fun linksKeepTheirWholeTarget() {
        val link = parseInline("[map](https://example.com/a_(b)?x=1)").single() as MarkdownSpan.Link
        assertEquals("https://example.com/a_(b)?x=1", link.url)
        val plain = parseInline("[draft] text")
        assertEquals(listOf(MarkdownSpan.Text("[draft] text")), plain)
    }

    @Test
    fun htmlAndScriptsStayText() {
        val source = "<script>alert('x')</script>\n\n<b>bold</b> &amp; <a href=\"https://evil.example\">go</a>"
        val blocks = parseMarkdown(source)
        assertEquals(2, blocks.size)
        val spans = blocks.flatMap { block ->
            when (block) {
                is MarkdownBlock.Paragraph -> block.spans
                else -> emptyList()
            }
        }
        assertTrue(spans.all { it is MarkdownSpan.Text })
        assertEquals(source, markdownPlainText(source))
    }

    @Test
    fun imagesBecomeTextAndNeverLoadAnything() {
        val spans = parseInline("before ![Logo](https://example.com/logo.png) after")
        assertTrue(spans.any { it is MarkdownSpan.Image && it.alt == "Logo" && it.url == "https://example.com/logo.png" })
        assertEquals("[Logo]", markdownPlainText("![Logo](https://example.com/logo.png)"))
        assertEquals("[https://example.com/a.png]", markdownPlainText("![](https://example.com/a.png)"))
    }

    @Test
    fun plainTextFlattensEveryBlock() {
        val source = "# Plan\n\n- [x] tickets\n- [ ] hotel\n\n1. first\n2. second\n\n**bold** `code` [site](https://example.com)\n\n> note\n\n```\ncode line\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |"
        val plain = markdownPlainText(source)
        assertEquals(
            "Plan\n\n- [x] tickets\n- [ ] hotel\n\n1. first\n2. second\n\nbold code site\n\n> note\n\ncode line\n\nA | B\n1 | 2",
            plain,
        )
    }

    @Test
    fun listItemsKeepContinuationLines() {
        val block = parseMarkdown("- first line\n  second line\n- next").single() as MarkdownBlock.ListBlock
        assertEquals(2, block.items.size)
        assertEquals("first line\nsecond line", (block.items[0].spans.single() as MarkdownSpan.Text).text)
        assertEquals(MarkdownItem(listOf(MarkdownSpan.Text("next")), null), block.items[1])
    }
}
