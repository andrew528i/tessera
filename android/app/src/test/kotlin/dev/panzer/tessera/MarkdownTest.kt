package dev.panzer.tessera

import dev.panzer.tessera.ui.MarkdownBlock
import dev.panzer.tessera.ui.MarkdownItem
import dev.panzer.tessera.ui.MarkdownSpan
import dev.panzer.tessera.ui.boundedLinkTarget
import dev.panzer.tessera.ui.canOpenLink
import dev.panzer.tessera.ui.fitTableWidths
import dev.panzer.tessera.ui.linkTarget
import dev.panzer.tessera.ui.looksMarkdown
import dev.panzer.tessera.ui.markdownPlainText
import dev.panzer.tessera.ui.markdownTooLarge
import dev.panzer.tessera.ui.parseInline
import dev.panzer.tessera.ui.parseMarkdown
import androidx.compose.ui.unit.dp
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
        assertEquals(listOf(null, true, false), bullets.items.map { it.checked })
        assertEquals(listOf("one", "done", "todo"), bullets.items.map { (it.spans.single() as MarkdownSpan.Text).text })
        val ordered = blocks[4] as MarkdownBlock.ListBlock
        assertTrue(ordered.items.all { it.ordered })
        assertEquals(listOf(1, 2), ordered.items.map { it.number })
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
        assertEquals(listOf(MarkdownSpan.Text("3*4*5 = 60")), parseInline("3*4*5 = 60"))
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
    fun linkTargetsAreTrimmedBoundedAndSchemeLessOnesBecomeWebLinks() {
        assertEquals("https://example.com", linkTarget(" example.com "))
        assertEquals("https://www.example.com/a", linkTarget("www.example.com/a"))
        assertEquals("mailto:me@example.com", linkTarget(" mailto:me@example.com "))
        assertTrue(canOpenLink("https://example.com"))
        assertTrue(canOpenLink("HTTP://example.com"))
        assertFalse(canOpenLink("mailto:me@example.com"))
        val long = "https://example.com/" + "a".repeat(500)
        val bounded = boundedLinkTarget(long)
        assertTrue(bounded.length <= 160)
        assertTrue(bounded.startsWith("https://example.com/"))
        assertTrue(bounded.contains("\u2026"))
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
            "Plan\n\n\u2611 tickets\n\u2610 hotel\n\n1. first\n2. second\n\nbold code site (https://example.com)\n\nnote\n\ncode line\n\nA  B\n1  2",
            plain,
        )
        val numbered = markdownPlainText("3. third\n4. fourth\n\n---\n\n> quoted")
        assertEquals("3. third\n4. fourth\n\nquoted", numbered)
        assertFalse(numbered.contains("---"))
        assertFalse(numbered.contains("> "))
    }

    @Test
    fun listItemsKeepContinuationLines() {
        val block = parseMarkdown("- first line\n  second line\n- next").single() as MarkdownBlock.ListBlock
        assertEquals(2, block.items.size)
        assertEquals("first line\nsecond line", (block.items[0].spans.single() as MarkdownSpan.Text).text)
        assertEquals(MarkdownItem(listOf(MarkdownSpan.Text("next")), null, line = 2), block.items[1])
    }

    @Test
    fun nestedListsKeepTheirIndentation() {
        val block = parseMarkdown("- one\n  - nested\n    - deeper\n- two").single() as MarkdownBlock.ListBlock
        assertEquals(listOf(0, 1, 2, 0), block.items.map { it.level })
        assertEquals(listOf("one", "nested", "deeper", "two"), block.items.map { (it.spans.single() as MarkdownSpan.Text).text })
        assertTrue(markdownPlainText("- one\n  - nested").contains("  \u2022 nested"))
    }

    @Test
    fun raggedTablesArePaddedToTheSameGrid() {
        val table = parseMarkdown("| A | B |\n| --- | --- |\n| 1 |\n| 2 | 3 | 4 |").single() as MarkdownBlock.Table
        assertEquals(3, table.headers.size)
        assertTrue(table.rows.all { it.size == 3 })
        assertEquals("A  B\n1  ", markdownPlainText("| A | B |\n| --- | --- |\n| 1 |"))
        assertEquals("4", (table.rows[1][2].single() as MarkdownSpan.Text).text)
    }

    @Test
    fun checklistBoxesCarryTheSourceLineTheCoreMarks() {
        val file = listOf(
            File("../../core/tests/fixtures/markdown_tasks.txt"),
            File("../core/tests/fixtures/markdown_tasks.txt"),
            File(System.getProperty("user.dir") ?: ".", "../../core/tests/fixtures/markdown_tasks.txt"),
        ).firstOrNull { it.exists() }
        assertTrue("fixture file not found", file != null)
        val cases = file!!.readLines().filter { it.isNotBlank() }
        assertTrue(cases.size >= 5)
        for (case in cases) {
            val expected = case.substringBefore('\t').split(',').filter { it.isNotEmpty() }.map { it.toInt() }
            val text = case.substringAfter('\t').replace("\\r", "\r").replace("\\n", "\n")
            val lines = parseMarkdown(text).filterIsInstance<MarkdownBlock.ListBlock>().flatMap { it.items }.filter { it.checked != null }.map { it.line }
            assertEquals(text, expected, lines)
        }
    }

    @Test
    fun theSharedFixtureSetMatchesTheCoreRule() {
        val file = listOf(
            File("../../core/tests/fixtures/markdown_looks.txt"),
            File("../core/tests/fixtures/markdown_looks.txt"),
            File(System.getProperty("user.dir") ?: ".", "../../core/tests/fixtures/markdown_looks.txt"),
        ).firstOrNull { it.exists() }
        assertTrue("fixture file not found", file != null)
        val lines = file!!.readLines().filter { it.isNotBlank() }
        assertTrue(lines.size > 20)
        for (line in lines) {
            val expected = line.substringBefore('\t')
            val text = line.substringAfter('\t').replace("\\n", "\n")
            assertEquals(text, expected == "1", looksMarkdown(text))
            val plain = markdownPlainText(text)
            val blocks = parseMarkdown(text)
            if (expected == "1") {
                assertTrue("the renderer shows $text as formatting: $plain", plain != text || blocks.any { it !is MarkdownBlock.Paragraph })
            } else {
                assertEquals("a plain note renders as its own text: $text", text, plain)
            }
        }
    }

    @Test
    fun hugeNotesAndUnmatchedMarkersStayFastAndDoNotRecurseForever() {
        val huge = "* ".repeat(500_000)
        val started = System.nanoTime()
        val blocks = parseMarkdown(huge)
        assertTrue(blocks.size <= 2)
        val inline = parseInline("*".repeat(20_000))
        assertTrue(inline.isNotEmpty())
        val nested = parseInline("*".repeat(2000) + "x" + "*".repeat(2000))
        assertTrue(nested.isNotEmpty())
        val elapsed = (System.nanoTime() - started) / 1_000_000
        assertTrue("took ${elapsed}ms", elapsed < 3000)
        assertTrue(markdownTooLarge("x".repeat(60 * 1024 + 1)))
        assertFalse(markdownTooLarge("x".repeat(60 * 1024)))
        assertTrue("the guard counts UTF-8 bytes like the core", markdownTooLarge("я".repeat(30721)))
        assertFalse(markdownTooLarge("я".repeat(30720)))
        assertTrue("a note at the core 64 KB limit is still too long to format", markdownTooLarge("x".repeat(64 * 1024)))
    }

    @Test
    fun linksWithAPortAndBlankTargetsAreHandled() {
        assertEquals("https://example.com:8080/venue", linkTarget("example.com:8080/venue"))
        assertEquals("https://localhost:3000", linkTarget("localhost:3000"))
        assertEquals("https://example.com/path", linkTarget("https://example.com/path"))
        assertEquals("mailto:me@example.com", linkTarget("mailto:me@example.com"))
        assertEquals("tel:5551234", linkTarget("tel:5551234"))
        assertEquals("sms:12345", linkTarget("sms:12345"))
        assertFalse(canOpenLink(linkTarget("tel:5551234")!!))
        assertFalse(canOpenLink(linkTarget("sms:12345")!!))
        assertEquals(null, linkTarget("   "))
        assertTrue(canOpenLink(linkTarget("example.com:8080/venue")!!))
        assertTrue(parseInline("[a](   )").all { it is MarkdownSpan.Text })
        assertTrue(parseInline("[a]()").all { it is MarkdownSpan.Text })
    }

    @Test
    fun tablesFillTheCardWidthAndScrollOnlyWhenWider() {
        val narrow = fitTableWidths(listOf(100.dp, 50.dp), 300.dp)
        assertEquals(300f, narrow.fold(0f) { sum, width -> sum + width.value }, 0.5f)
        assertEquals(200f, narrow[0].value, 0.5f)
        assertEquals(100f, narrow[1].value, 0.5f)
        val wider = listOf(200.dp, 200.dp)
        assertEquals(wider, fitTableWidths(wider, 300.dp))
    }
}
