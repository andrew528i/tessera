package dev.panzer.tessera.ui

import androidx.compose.foundation.background
import android.content.Context
import android.content.Intent
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.core.net.toUri
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.LinkInteractionListener
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.ui.components.SelectionMark
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette

sealed interface MarkdownSpan {
    data class Text(val text: String) : MarkdownSpan
    data class Bold(val spans: List<MarkdownSpan>) : MarkdownSpan
    data class Italic(val spans: List<MarkdownSpan>) : MarkdownSpan
    data class Strike(val spans: List<MarkdownSpan>) : MarkdownSpan
    data class Code(val text: String) : MarkdownSpan
    data class Link(val spans: List<MarkdownSpan>, val url: String) : MarkdownSpan
    data class Image(val alt: String, val url: String) : MarkdownSpan
}

data class MarkdownItem(val spans: List<MarkdownSpan>, val checked: Boolean? = null)

sealed interface MarkdownBlock {
    data class Heading(val level: Int, val spans: List<MarkdownSpan>) : MarkdownBlock
    data class Paragraph(val spans: List<MarkdownSpan>) : MarkdownBlock
    data class ListBlock(val ordered: Boolean, val items: List<MarkdownItem>) : MarkdownBlock
    data class Quote(val spans: List<MarkdownSpan>) : MarkdownBlock
    data class CodeBlock(val language: String, val text: String) : MarkdownBlock
    data class Table(val headers: List<List<MarkdownSpan>>, val rows: List<List<List<MarkdownSpan>>>) : MarkdownBlock
    data object Rule : MarkdownBlock
}

private data class ListMarker(val ordered: Boolean, val content: String)

private val TASK = Regex("""^\[([ xX])](?:\s+(.*))?$""", RegexOption.DOT_MATCHES_ALL)
private val WHITESPACE = Regex("\\s+")

fun parseMarkdown(source: String): List<MarkdownBlock> {
    val lines = source.replace("\r\n", "\n").replace('\r', '\n').split('\n')
    val blocks = mutableListOf<MarkdownBlock>()
    var index = 0
    while (index < lines.size) {
        val line = lines[index]
        val trimmed = line.trim()
        if (trimmed.isEmpty()) {
            index++
            continue
        }
        val fence = fenceOf(trimmed)
        if (fence != null) {
            val language = trimmed.removePrefix(fence).trim()
            val body = mutableListOf<String>()
            index++
            while (index < lines.size && fenceOf(lines[index].trim()) != fence) {
                body += lines[index]
                index++
            }
            if (index < lines.size) index++
            blocks += MarkdownBlock.CodeBlock(language, body.joinToString("\n"))
            continue
        }
        val heading = headingOf(trimmed)
        if (heading != null) {
            blocks += MarkdownBlock.Heading(heading.first, parseInline(heading.second))
            index++
            continue
        }
        if (isRule(trimmed)) {
            blocks += MarkdownBlock.Rule
            index++
            continue
        }
        if (trimmed.contains('|') && index + 1 < lines.size && isTableRule(lines[index + 1].trim())) {
            val headers = tableCells(line)
            index += 2
            val rows = mutableListOf<List<List<MarkdownSpan>>>()
            while (index < lines.size) {
                val row = lines[index].trim()
                if (row.isEmpty() || !row.contains('|') || isRule(row)) break
                rows += tableCells(row)
                index++
            }
            blocks += MarkdownBlock.Table(headers, rows)
            continue
        }
        if (quoteStart(trimmed)) {
            val quoted = mutableListOf<String>()
            while (index < lines.size && quoteStart(lines[index].trim())) {
                val current = lines[index].trim()
                quoted += if (current == ">") "" else current.removePrefix(">").trimStart()
                index++
            }
            blocks += MarkdownBlock.Quote(parseInline(quoted.joinToString("\n")))
            continue
        }
        val first = listMarker(line)
        if (first != null) {
            val ordered = first.ordered
            val items = mutableListOf<Pair<ListMarker, MutableList<String>>>()
            while (index < lines.size) {
                val current = lines[index]
                val currentTrimmed = current.trim()
                if (currentTrimmed.isEmpty()) {
                    val next = lines.getOrNull(index + 1)?.let(::listMarker)
                    if (next != null && next.ordered == ordered) {
                        index++
                        continue
                    }
                    break
                }
                val marker = listMarker(current)
                if (marker != null && marker.ordered == ordered) {
                    items += marker to mutableListOf(marker.content)
                    index++
                    continue
                }
                if (marker != null) break
                if (headingOf(currentTrimmed) != null || fenceOf(currentTrimmed) != null || isRule(currentTrimmed) || quoteStart(currentTrimmed)) break
                if (items.isEmpty()) break
                items.last().second += currentTrimmed
                index++
            }
            val parsed = items.map { (_, body) ->
                var text = body.joinToString("\n").trim()
                var checked: Boolean? = null
                if (!ordered) {
                    val task = TASK.find(text)
                    if (task != null) {
                        checked = task.groupValues[1].lowercase() == "x"
                        text = task.groupValues[2]
                    }
                }
                MarkdownItem(parseInline(text), checked)
            }
            blocks += MarkdownBlock.ListBlock(ordered, parsed)
            continue
        }
        val paragraph = mutableListOf<String>()
        while (index < lines.size) {
            val current = lines[index]
            val currentTrimmed = current.trim()
            if (currentTrimmed.isEmpty() || headingOf(currentTrimmed) != null || fenceOf(currentTrimmed) != null || isRule(currentTrimmed) || quoteStart(currentTrimmed) || listMarker(current) != null) break
            if (currentTrimmed.contains('|') && index + 1 < lines.size && isTableRule(lines[index + 1].trim())) break
            paragraph += currentTrimmed
            index++
        }
        blocks += MarkdownBlock.Paragraph(parseInline(paragraph.joinToString("\n")))
    }
    return blocks
}

private fun fenceOf(line: String): String? = when {
    line.startsWith("```") -> "```"
    line.startsWith("~~~") -> "~~~"
    else -> null
}

private fun headingOf(line: String): Pair<Int, String>? {
    val hashes = line.takeWhile { it == '#' }.length
    if (hashes !in 1..6) return null
    val rest = line.substring(hashes)
    if (!rest.startsWith(" ")) return null
    val title = rest.trim()
    return if (title.isEmpty()) null else hashes to title
}

private fun isRule(line: String): Boolean {
    val compact = line.filterNot { it.isWhitespace() }
    if (compact.length < 3) return false
    return compact.all { it == '-' } || compact.all { it == '*' } || compact.all { it == '_' }
}

private fun quoteStart(line: String): Boolean = line == ">" || line.startsWith("> ")

private fun listMarker(line: String): ListMarker? {
    val trimmed = line.trimStart()
    for (marker in listOf("- ", "* ", "+ ")) {
        if (trimmed.startsWith(marker)) return ListMarker(false, trimmed.removePrefix(marker))
    }
    val digits = trimmed.takeWhile { it.isDigit() }
    if (digits.isEmpty() || digits.length > 9) return null
    val rest = trimmed.substring(digits.length)
    if (rest.startsWith(". ") || rest.startsWith(") ")) return ListMarker(true, rest.substring(2))
    return null
}

private fun isTableRule(line: String): Boolean {
    if (!line.contains('|')) return false
    val cells = line.trim('|').split('|').map { it.trim() }
    return cells.isNotEmpty() && cells.all { cell -> cell.isNotEmpty() && cell.contains('-') && cell.all { it == '-' || it == ':' } }
}

private fun tableCells(line: String): List<List<MarkdownSpan>> =
    line.trim().trim('|').split('|').map { parseInline(it.trim()) }

private fun delimited(text: String, markerStart: Int, marker: String, wordBoundary: Boolean = false): Int {
    val start = markerStart + marker.length
    if (wordBoundary && markerStart > 0 && text[markerStart - 1].isLetterOrDigit()) return -1
    var index = start
    while (index <= text.length - marker.length) {
        if (text.startsWith(marker, index) && text[index - 1] != '\\') {
            val inner = text.substring(start, index)
            val after = index + marker.length
            val nextOk = !wordBoundary || after >= text.length || !text[after].isLetterOrDigit()
            if (inner.isNotBlank() && !inner.first().isWhitespace() && !inner.last().isWhitespace() && nextOk) return index
        }
        index++
    }
    return -1
}

private fun parseTarget(text: String, start: Int): Pair<String, Int>? {
    if (text.getOrNull(start) != '(') return null
    var depth = 0
    var index = start
    while (index < text.length) {
        when (text[index]) {
            '(' -> depth++
            ')' -> {
                depth--
                if (depth == 0) return text.substring(start + 1, index).trim() to index + 1
            }
        }
        index++
    }
    return null
}

fun parseInline(text: String): List<MarkdownSpan> {
    val spans = mutableListOf<MarkdownSpan>()
    val literal = StringBuilder()
    fun flush() {
        if (literal.isNotEmpty()) {
            spans += MarkdownSpan.Text(literal.toString())
            literal.clear()
        }
    }
    var index = 0
    while (index < text.length) {
        val character = text[index]
        when {
            character == '\\' && index + 1 < text.length && text[index + 1] in "\\`*_{}[]()#+-.!>~|" -> {
                literal.append(text[index + 1])
                index += 2
            }
            character == '`' -> {
                var run = 0
                while (index + run < text.length && text[index + run] == '`') run++
                val marker = "`".repeat(run)
                val close = delimited(text, index, marker)
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Code(text.substring(index + run, close).trim().replace(WHITESPACE, " "))
                    index = close + run
                } else {
                    literal.append(marker)
                    index += run
                }
            }
            (character == '*' || character == '_') && index + 1 < text.length && text[index + 1] == character -> {
                val marker = "$character$character"
                val close = delimited(text, index, marker, wordBoundary = character == '_')
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Bold(parseInline(text.substring(index + 2, close)))
                    index = close + 2
                } else {
                    literal.append(marker)
                    index += 2
                }
            }
            character == '~' && index + 1 < text.length && text[index + 1] == '~' -> {
                val close = delimited(text, index, "~~")
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Strike(parseInline(text.substring(index + 2, close)))
                    index = close + 2
                } else {
                    literal.append("~~")
                    index += 2
                }
            }
            character == '!' && index + 1 < text.length && text[index + 1] == '[' -> {
                val close = text.indexOf(']', index + 2)
                val target = close.takeIf { it > 0 }?.let { parseTarget(text, it + 1) }
                if (close > 0 && target != null) {
                    flush()
                    spans += MarkdownSpan.Image(text.substring(index + 2, close), target.first)
                    index = target.second
                } else {
                    literal.append('!')
                    index++
                }
            }
            character == '[' -> {
                val close = text.indexOf(']', index + 1)
                val target = close.takeIf { it > 0 }?.let { parseTarget(text, it + 1) }
                if (close > 0 && target != null && target.first.isNotEmpty()) {
                    flush()
                    spans += MarkdownSpan.Link(parseInline(text.substring(index + 1, close)), target.first)
                    index = target.second
                } else {
                    literal.append('[')
                    index++
                }
            }
            character == '*' || character == '_' -> {
                val close = delimited(text, index, character.toString(), wordBoundary = character == '_')
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Italic(parseInline(text.substring(index + 1, close)))
                    index = close + 1
                } else {
                    literal.append(character)
                    index++
                }
            }
            else -> {
                literal.append(character)
                index++
            }
        }
    }
    flush()
    return spans
}

fun markdownPlainText(source: String): String = parseMarkdown(source).joinToString("\n\n") { block ->
    when (block) {
        is MarkdownBlock.Heading -> plainSpans(block.spans)
        is MarkdownBlock.Paragraph -> plainSpans(block.spans)
        is MarkdownBlock.ListBlock -> block.items.mapIndexed { index, item ->
            val prefix = when {
                item.checked != null -> if (item.checked == true) "- [x] " else "- [ ] "
                block.ordered -> "${index + 1}. "
                else -> "- "
            }
            prefix + plainSpans(item.spans)
        }.joinToString("\n")
        is MarkdownBlock.Quote -> plainSpans(block.spans).lines().joinToString("\n") { "> $it" }
        is MarkdownBlock.CodeBlock -> block.text
        is MarkdownBlock.Table -> (listOf(block.headers) + block.rows).joinToString("\n") { row -> row.joinToString(" | ") { plainSpans(it) } }
        MarkdownBlock.Rule -> "---"
    }
}

fun plainSpans(spans: List<MarkdownSpan>): String = spans.joinToString("") { span ->
    when (span) {
        is MarkdownSpan.Text -> span.text
        is MarkdownSpan.Bold -> plainSpans(span.spans)
        is MarkdownSpan.Italic -> plainSpans(span.spans)
        is MarkdownSpan.Strike -> plainSpans(span.spans)
        is MarkdownSpan.Code -> span.text
        is MarkdownSpan.Link -> plainSpans(span.spans)
        is MarkdownSpan.Image -> "[${span.alt.ifEmpty { span.url }}]"
    }
}

private fun AnnotatedString.Builder.appendSpans(spans: List<MarkdownSpan>, onLink: (String) -> Unit, accent: Color, raised: Color, muted: Color, image: String, unnamedImage: String) {
    spans.forEach { span ->
        when (span) {
            is MarkdownSpan.Text -> append(span.text)
            is MarkdownSpan.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { appendSpans(span.spans, onLink, accent, raised, muted, image, unnamedImage) }
            is MarkdownSpan.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { appendSpans(span.spans, onLink, accent, raised, muted, image, unnamedImage) }
            is MarkdownSpan.Strike -> withStyle(SpanStyle(textDecoration = TextDecoration.LineThrough)) { appendSpans(span.spans, onLink, accent, raised, muted, image, unnamedImage) }
            is MarkdownSpan.Code -> withStyle(SpanStyle(fontFamily = Mono, background = raised)) { append(span.text) }
            is MarkdownSpan.Link -> withLink(
                LinkAnnotation.Clickable(
                    tag = "md:${length}:${span.url}",
                    styles = TextLinkStyles(style = SpanStyle(color = accent, textDecoration = TextDecoration.Underline)),
                    linkInteractionListener = LinkInteractionListener { onLink(span.url) },
                ),
            ) {
                appendSpans(span.spans, onLink, accent, raised, muted, image, unnamedImage)
            }
            is MarkdownSpan.Image -> withStyle(SpanStyle(color = muted, fontStyle = FontStyle.Italic)) {
                append(if (span.alt.isEmpty()) unnamedImage else image.format(span.alt))
            }
        }
    }
}

@Composable
private fun annotated(spans: List<MarkdownSpan>, onLink: (String) -> Unit): AnnotatedString {
    val accent = Palette.accent
    val raised = Palette.raised
    val muted = Palette.muted
    val image = stringResource(R.string.markdown_image)
    val unnamed = stringResource(R.string.markdown_image_unnamed)
    return remember(spans, accent, raised, muted, image, unnamed) {
        buildAnnotatedString { appendSpans(spans, onLink, accent, raised, muted, image, unnamed) }
    }
}

@Composable
fun MarkdownView(text: String, onLink: (String) -> Unit, modifier: Modifier = Modifier, tag: String = "markdown") {
    val blocks = remember(text) { parseMarkdown(text) }
    Column(modifier.testTag(tag), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        blocks.forEach { block -> MarkdownBlockView(block, onLink) }
    }
}

@Composable
private fun TableRow(cells: List<List<MarkdownSpan>>, header: Boolean, onLink: (String) -> Unit) {
    Row(Modifier.fillMaxWidth().background(if (header) Palette.raised else Palette.surface)) {
        val style = if (header) MaterialTheme.typography.labelMedium else MaterialTheme.typography.bodyMedium
        cells.forEach { cell ->
            Text(
                annotated(cell, onLink),
                style = style,
                color = if (header) Palette.muted else Palette.text,
                modifier = Modifier.weight(1f).padding(horizontal = 10.dp, vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun MarkdownBlockView(block: MarkdownBlock, onLink: (String) -> Unit) {
    val doneLabel = stringResource(R.string.markdown_done)
    val todoLabel = stringResource(R.string.markdown_todo)
    when (block) {
        is MarkdownBlock.Heading -> {
            val style = when (block.level) {
                1 -> MaterialTheme.typography.headlineMedium
                2 -> MaterialTheme.typography.titleLarge
                3 -> MaterialTheme.typography.titleMedium
                else -> MaterialTheme.typography.labelLarge
            }
            Text(annotated(block.spans, onLink), style = style, color = Palette.text, modifier = Modifier.testTag("md:heading"))
        }
        is MarkdownBlock.Paragraph -> Text(annotated(block.spans, onLink), style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.testTag("md:paragraph"))
        is MarkdownBlock.ListBlock -> Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("md:list")) {
            block.items.forEachIndexed { index, item ->
                val checked = item.checked
                Row(verticalAlignment = Alignment.Top, modifier = Modifier.testTag("md:item")) {
                    when {
                        checked != null -> Box(
                            Modifier
                                .semantics { contentDescription = if (checked) doneLabel else todoLabel }
                                .testTag(if (checked) "md:checked" else "md:unchecked")
                                .padding(top = 1.dp),
                        ) { SelectionMark(checked) }
                        else -> Text(
                            if (block.ordered) "${index + 1}." else "•",
                            style = MaterialTheme.typography.bodyLarge,
                            color = Palette.muted,
                            modifier = Modifier.widthIn(min = if (block.ordered) 28.dp else 20.dp),
                        )
                    }
                    Spacer(Modifier.width(8.dp))
                    Text(annotated(item.spans, onLink), style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.weight(1f))
                }
            }
        }
        is MarkdownBlock.Quote -> Row(Modifier.height(IntrinsicSize.Min).testTag("md:quote")) {
            Box(Modifier.width(3.dp).fillMaxHeight().background(Palette.outline))
            Spacer(Modifier.width(10.dp))
            Text(annotated(block.spans, onLink), style = MaterialTheme.typography.bodyLarge, color = Palette.muted, modifier = Modifier.weight(1f))
        }
        is MarkdownBlock.CodeBlock -> Box(
            Modifier
                .fillMaxWidth()
                .clip(MaterialTheme.shapes.small)
                .background(Palette.raised)
                .padding(14.dp),
        ) {
            SelectionContainer {
                Text(block.text, style = MaterialTheme.typography.bodyMedium, fontFamily = Mono, color = Palette.text, modifier = Modifier.testTag("md:code"))
            }
        }
        is MarkdownBlock.Table -> Column(
            Modifier
                .fillMaxWidth()
                .clip(MaterialTheme.shapes.small)
                .background(Palette.surface)
                .testTag("md:table"),
        ) {
            TableRow(block.headers, true, onLink)
            block.rows.forEach { cells ->
                Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.outline))
                TableRow(cells, false, onLink)
            }
        }
        MarkdownBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(Palette.outline))
    }
}

@Composable
fun MarkdownLinkDialog(url: String?, onDismiss: () -> Unit, onOpen: (String) -> Unit) {
    val target = url ?: return
    val canOpen = target.trim().lowercase().let { it.startsWith("http://") || it.startsWith("https://") }
    Ungated {
        AlertDialog(
            onDismissRequest = onDismiss,
            modifier = Modifier.veiled().testTag("mdLinkDialog"),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.markdown_link_title)) },
            text = { Text(target, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("mdLinkTarget")) },
            confirmButton = {
                if (canOpen) {
                    TextButton(onClick = { onDismiss(); onOpen(target) }, modifier = Modifier.testTag("mdLinkOpen")) { Text(stringResource(R.string.vault_open)) }
                }
            },
            dismissButton = { TextButton(onClick = onDismiss, modifier = Modifier.testTag("mdLinkCancel")) { Text(stringResource(R.string.entry_cancel)) } },
        )
    }
}

fun openWebLink(context: Context, url: String): Boolean {
    val app = TesseraApplication.of(context)
    app.expectingReturn = true
    val opened = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) }.isSuccess
    if (!opened) app.expectingReturn = false
    return opened
}
