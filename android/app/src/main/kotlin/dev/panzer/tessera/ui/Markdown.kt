package dev.panzer.tessera.ui

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CollectionInfo
import androidx.compose.ui.semantics.CollectionItemInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.collectionInfo
import androidx.compose.ui.semantics.collectionItemInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.LinkInteractionListener
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.ui.components.SelectionMark
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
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

data class MarkdownItem(
    val spans: List<MarkdownSpan>,
    val checked: Boolean? = null,
    val level: Int = 0,
    val ordered: Boolean = false,
    val number: Int? = null,
    val line: Int = 0,
)

sealed interface MarkdownBlock {
    data class Heading(val level: Int, val spans: List<MarkdownSpan>) : MarkdownBlock
    data class Paragraph(val spans: List<MarkdownSpan>) : MarkdownBlock
    data class ListBlock(val items: List<MarkdownItem>) : MarkdownBlock
    data class Quote(val spans: List<MarkdownSpan>) : MarkdownBlock
    data class CodeBlock(val language: String, val text: String) : MarkdownBlock
    data class Table(val headers: List<List<MarkdownSpan>>, val rows: List<List<List<MarkdownSpan>>>) : MarkdownBlock
    data object Rule : MarkdownBlock
}

private data class ListMarker(val ordered: Boolean, val content: String, val level: Int, val number: Int?)

private const val MAX_RENDER_BYTES = 60 * 1024
private const val MAX_INLINE_DEPTH = 8
private const val MAX_INLINE_STEPS = 20_000

fun markdownTooLarge(source: String): Boolean {
    if (source.length > MAX_RENDER_BYTES) return true
    if (source.length <= MAX_RENDER_BYTES / 4) return false
    return source.toByteArray(Charsets.UTF_8).size > MAX_RENDER_BYTES
}

private val TASK = Regex("""^\[([ xX])](?:\s+(.*))?$""", RegexOption.DOT_MATCHES_ALL)
private val WHITESPACE = Regex("\\s+")

fun parseMarkdown(source: String): List<MarkdownBlock> {
    if (markdownTooLarge(source)) return listOf(MarkdownBlock.Paragraph(listOf(MarkdownSpan.Text(source))))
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
            val rawHeaders = tableCells(line)
            index += 2
            val rawRows = mutableListOf<List<List<MarkdownSpan>>>()
            while (index < lines.size) {
                val row = lines[index].trim()
                if (row.isEmpty() || !row.contains('|') || isRule(row)) break
                rawRows += tableCells(row)
                index++
            }
            val columns = maxOf(rawHeaders.size, rawRows.maxOfOrNull { it.size } ?: 0)
            val empty: List<MarkdownSpan> = emptyList()
            fun fit(cells: List<List<MarkdownSpan>>): List<List<MarkdownSpan>> = List(columns) { column -> cells.getOrElse(column) { empty } }
            blocks += MarkdownBlock.Table(fit(rawHeaders), rawRows.map(::fit))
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
            val items = mutableListOf<Triple<ListMarker, Int, MutableList<String>>>()
            while (index < lines.size) {
                val current = lines[index]
                val currentTrimmed = current.trim()
                if (currentTrimmed.isEmpty()) {
                    val next = lines.getOrNull(index + 1)?.let(::listMarker)
                    if (next != null && (next.ordered == first.ordered || next.level != first.level)) {
                        index++
                        continue
                    }
                    break
                }
                val marker = listMarker(current)
                if (marker != null && marker.level == first.level && marker.ordered != first.ordered) break
                if (marker != null) {
                    items += Triple(marker, index, mutableListOf(marker.content))
                    index++
                    continue
                }
                if (headingOf(currentTrimmed) != null || fenceOf(currentTrimmed) != null || isRule(currentTrimmed) || quoteStart(currentTrimmed)) break
                if (items.isEmpty()) break
                items.last().third += currentTrimmed
                index++
            }
            val parsed = items.map { (marker, line, body) ->
                var text = body.joinToString("\n").trim()
                var checked: Boolean? = null
                if (!marker.ordered) {
                    val task = TASK.find(text)
                    if (task != null) {
                        checked = task.groupValues[1].lowercase() == "x"
                        text = task.groupValues[2]
                    }
                }
                MarkdownItem(parseInline(text), checked, marker.level, marker.ordered, marker.number, line)
            }
            blocks += MarkdownBlock.ListBlock(parsed)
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
    val indent = line.takeWhile { it == ' ' || it == '\t' }.sumOf { if (it == '\t') 4 else 1 }
    val level = (indent / 2).coerceAtMost(8)
    val trimmed = line.trimStart()
    for (marker in listOf("- ", "* ", "+ ")) {
        if (trimmed.startsWith(marker)) return ListMarker(false, trimmed.removePrefix(marker), level, null)
    }
    val digits = trimmed.takeWhile { it.isDigit() }
    if (digits.isEmpty() || digits.length > 9) return null
    val rest = trimmed.substring(digits.length)
    if (rest.startsWith(". ") || rest.startsWith(") ")) return ListMarker(true, rest.substring(2), level, digits.toIntOrNull())
    return null
}

private fun isTableRule(line: String): Boolean {
    if (!line.contains('|')) return false
    val cells = line.trim('|').split('|').map { it.trim() }
    return cells.isNotEmpty() && cells.all { cell -> cell.isNotEmpty() && cell.contains('-') && cell.all { it == '-' || it == ':' } }
}

private fun tableCells(line: String): List<List<MarkdownSpan>> =
    line.trim().trim('|').split('|').map { parseInline(it.trim()) }

private fun delimited(text: String, markerStart: Int, marker: String, wordBoundary: Boolean = false, budget: IntArray): Int {
    val start = markerStart + marker.length
    if (wordBoundary && markerStart > 0 && text[markerStart - 1].isLetterOrDigit()) return -1
    var index = start
    val last = text.length - marker.length
    while (index <= last) {
        budget[0]--
        if (budget[0] < 0) return -1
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

private fun findChar(text: String, character: Char, from: Int, budget: IntArray): Int {
    var index = from
    while (index < text.length) {
        budget[0]--
        if (budget[0] < 0) return -1
        if (text[index] == character) return index
        index++
    }
    return -1
}

private fun parseTarget(text: String, start: Int, budget: IntArray): Pair<String, Int>? {
    if (text.getOrNull(start) != '(') return null
    var depth = 0
    var index = start
    while (index < text.length) {
        budget[0]--
        if (budget[0] < 0) return null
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

fun parseInline(text: String): List<MarkdownSpan> = parseInline(text, 0, intArrayOf(MAX_INLINE_STEPS))

private fun parseInline(text: String, depth: Int, budget: IntArray): List<MarkdownSpan> {
    if (depth >= MAX_INLINE_DEPTH) return listOf(MarkdownSpan.Text(text))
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
        if (budget[0] <= 0) {
            literal.append(text, index, text.length)
            break
        }
        budget[0]--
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
                val close = delimited(text, index, marker, budget = budget)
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
                val close = delimited(text, index, marker, wordBoundary = character == '_', budget = budget)
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Bold(parseInline(text.substring(index + 2, close), depth + 1, budget))
                    index = close + 2
                } else {
                    literal.append(marker)
                    index += 2
                }
            }
            character == '~' && index + 1 < text.length && text[index + 1] == '~' -> {
                val close = delimited(text, index, "~~", budget = budget)
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Strike(parseInline(text.substring(index + 2, close), depth + 1, budget))
                    index = close + 2
                } else {
                    literal.append("~~")
                    index += 2
                }
            }
            character == '!' && index + 1 < text.length && text[index + 1] == '[' -> {
                val close = findChar(text, ']', index + 2, budget)
                val target = close.takeIf { it > 0 }?.let { parseTarget(text, it + 1, budget) }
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
                val close = findChar(text, ']', index + 1, budget)
                val target = close.takeIf { it > 0 }?.let { parseTarget(text, it + 1, budget) }
                if (close > 0 && target != null && target.first.isNotBlank()) {
                    flush()
                    spans += MarkdownSpan.Link(parseInline(text.substring(index + 1, close), depth + 1, budget), target.first)
                    index = target.second
                } else {
                    literal.append('[')
                    index++
                }
            }
            character == '*' || character == '_' -> {
                val close = delimited(text, index, character.toString(), wordBoundary = true, budget = budget)
                if (close >= 0) {
                    flush()
                    spans += MarkdownSpan.Italic(parseInline(text.substring(index + 1, close), depth + 1, budget))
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

fun markdownPlainText(source: String): String = parseMarkdown(source).mapNotNull { block ->
    when (block) {
        is MarkdownBlock.Heading -> plainSpans(block.spans)
        is MarkdownBlock.Paragraph -> plainSpans(block.spans)
        is MarkdownBlock.ListBlock -> block.items.joinToString("\n") { item ->
            val indent = "  ".repeat(item.level)
            val prefix = when {
                item.checked != null -> if (item.checked) "\u2611 " else "\u2610 "
                item.ordered -> "${item.number ?: 1}. "
                else -> "\u2022 "
            }
            indent + prefix + plainSpans(item.spans).replace("\n", "\n" + indent + " ".repeat(prefix.length))
        }
        is MarkdownBlock.Quote -> plainSpans(block.spans)
        is MarkdownBlock.CodeBlock -> block.text
        is MarkdownBlock.Table -> (listOf(block.headers) + block.rows).joinToString("\n") { row -> row.joinToString("  ") { plainSpans(it) } }
        MarkdownBlock.Rule -> null
    }
}.joinToString("\n\n")

fun plainSpans(spans: List<MarkdownSpan>): String = spans.joinToString("") { span ->
    when (span) {
        is MarkdownSpan.Text -> span.text
        is MarkdownSpan.Bold -> plainSpans(span.spans)
        is MarkdownSpan.Italic -> plainSpans(span.spans)
        is MarkdownSpan.Strike -> plainSpans(span.spans)
        is MarkdownSpan.Code -> span.text
        is MarkdownSpan.Link -> {
            val label = plainSpans(span.spans).trim()
            when {
                label.isEmpty() -> span.url
                label == span.url -> label
                else -> "$label (${span.url})"
            }
        }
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
fun MarkdownView(text: String, onLink: (String) -> Unit, modifier: Modifier = Modifier, tag: String = "markdown", onTask: ((MarkdownItem, Boolean) -> Unit)? = null) {
    val blocks = remember(text) { parseMarkdown(text) }
    SelectionContainer {
        Column(modifier.testTag(tag), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            blocks.forEachIndexed { index, block -> MarkdownBlockView(block, onLink, onTask, first = index == 0) }
        }
    }
}

private val BULLETS = listOf("\u2022", "\u25e6", "\u25aa")

private fun displayWidth(text: String): Int = text.sumOf { character -> if (character.code > 0x2E80) 2 else 1 }

@Composable
private fun TableRow(cells: List<List<MarkdownSpan>>, widths: List<Dp>, header: Boolean, striped: Boolean, onLink: (String) -> Unit) {
    Row(Modifier.background(if (header) Palette.raised else if (striped) Palette.raised.copy(alpha = 0.5f) else Palette.surface)) {
        val style = if (header) MaterialTheme.typography.labelMedium else MaterialTheme.typography.bodyMedium
        cells.forEachIndexed { column, cell ->
            Text(
                annotated(cell, onLink),
                style = style,
                fontWeight = if (header) FontWeight.SemiBold else null,
                color = Palette.text,
                modifier = Modifier.width(widths.getOrElse(column) { 72.dp }).padding(horizontal = 10.dp, vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun MarkdownBlockView(block: MarkdownBlock, onLink: (String) -> Unit, onTask: ((MarkdownItem, Boolean) -> Unit)?, first: Boolean) {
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
            Text(
                annotated(block.spans, onLink),
                style = style,
                color = Palette.text,
                modifier = Modifier.padding(top = if (first) 0.dp else if (block.level <= 2) 10.dp else 4.dp).semantics { heading() }.testTag("md:heading"),
            )
        }
        is MarkdownBlock.Paragraph -> Text(annotated(block.spans, onLink), style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.testTag("md:paragraph"))
        is MarkdownBlock.ListBlock -> Column(
            verticalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier.testTag("md:list").semantics { collectionInfo = CollectionInfo(rowCount = block.items.size, columnCount = 1) },
        ) {
            val digits = block.items.filter { it.ordered }.maxOfOrNull { (it.number ?: block.items.size).toString().length } ?: 1
            val numberWidth = (digits * 10 + 10).dp
            block.items.forEachIndexed { index, item ->
                val checked = item.checked
                val state = if (checked == true) doneLabel else todoLabel
                Row(
                    verticalAlignment = Alignment.Top,
                    modifier = Modifier
                        .padding(start = (item.level * 28).dp)
                        .then(if (checked != null && onTask != null) Modifier.toggleable(checked, interactionSource = null, indication = null, role = Role.Checkbox) { onTask(item, it) } else Modifier)
                        .semantics(mergeDescendants = checked != null) {
                            collectionItemInfo = CollectionItemInfo(index, 1, 0, 1)
                            if (checked != null) {
                                role = Role.Checkbox
                                stateDescription = state
                            }
                        }
                        .testTag("md:item"),
                ) {
                    when {
                        checked != null -> Box(
                            Modifier
                                .semantics {
                                    contentDescription = state
                                    role = Role.Checkbox
                                    stateDescription = state
                                }
                                .testTag(if (checked) "md:checked" else "md:unchecked")
                                .padding(top = 1.dp),
                        ) { SelectionMark(checked) }
                        else -> Text(
                            if (item.ordered) "${item.number ?: (index + 1)}." else BULLETS[item.level % BULLETS.size],
                            style = MaterialTheme.typography.bodyLarge,
                            color = Palette.muted,
                            textAlign = if (item.ordered) TextAlign.End else TextAlign.Center,
                            modifier = Modifier.width(if (item.ordered) numberWidth else 20.dp),
                        )
                    }
                    Spacer(Modifier.width(8.dp))
                    Text(
                        annotated(item.spans, onLink),
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (checked == true) Palette.muted else Palette.text,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
        is MarkdownBlock.Quote -> Row(
            Modifier
                .height(IntrinsicSize.Min)
                .clip(MaterialTheme.shapes.extraSmall)
                .background(Palette.steel.copy(alpha = 0.1f))
                .testTag("md:quote"),
        ) {
            Box(Modifier.width(3.dp).fillMaxHeight().background(Palette.steel))
            Text(
                annotated(block.spans, onLink),
                style = MaterialTheme.typography.bodyLarge,
                color = Palette.muted,
                modifier = Modifier.weight(1f).padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
            )
        }
        is MarkdownBlock.CodeBlock -> Box(
            Modifier
                .fillMaxWidth()
                .clip(MaterialTheme.shapes.small)
                .background(Palette.raised)
                .border(1.dp, Palette.outline, MaterialTheme.shapes.small)
                .horizontalScroll(rememberScrollState())
                .padding(14.dp),
        ) {
            SelectionContainer {
                Text(block.text, style = MaterialTheme.typography.bodyMedium, fontFamily = Mono, color = Palette.text, softWrap = false, modifier = Modifier.testTag("md:code"))
            }
        }
        is MarkdownBlock.Table -> {
            val columns = block.headers.size
            val content = List(columns) { column ->
                val width = (listOf(block.headers) + block.rows).maxOfOrNull { row -> displayWidth(plainSpans(row.getOrElse(column) { emptyList() })) } ?: 0
                (width.coerceIn(6, 32) * 9 + 24).dp
            }
            BoxWithConstraints(
                Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.small)
                    .background(Palette.surface)
                    .testTag("md:table"),
            ) {
                val widths = fitTableWidths(content, maxWidth)
                val total = widths.fold(0.dp) { sum, width -> sum + width }
                Box(Modifier.horizontalScroll(rememberScrollState())) {
                    Column(Modifier.width(total)) {
                        TableRow(block.headers, widths, header = true, striped = false, onLink = onLink)
                        block.rows.forEachIndexed { row, cells ->
                            Box(Modifier.width(total).height(1.dp).background(Palette.outline))
                            TableRow(cells, widths, header = false, striped = row % 2 == 1, onLink = onLink)
                        }
                    }
                }
            }
        }
        MarkdownBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).height(1.dp).background(Palette.outline).testTag("md:rule"))
    }
}

fun fitTableWidths(content: List<Dp>, available: Dp): List<Dp> {
    val total = content.fold(0.dp) { sum, width -> sum + width }
    if (total >= available || total <= 0.dp) return content
    val scale = available.value / total.value
    return content.map { it * scale }
}

private val LINK_SCHEME = Regex("^([A-Za-z][A-Za-z0-9+.-]*):(.*)$")
private val LINK_PORT = Regex("^[0-9]+([/?#].*)?$")

fun linkTarget(raw: String): String? {
    val target = raw.trim()
    if (target.isEmpty()) return null
    val scheme = LINK_SCHEME.matchEntire(target) ?: return "https://$target"
    val name = scheme.groupValues[1].lowercase()
    val rest = scheme.groupValues[2]
    val hostPort = !rest.startsWith("//") && LINK_PORT.matches(rest) && ('.' in name || name == "localhost")
    return if (hostPort) "https://$target" else target
}

fun canOpenLink(target: String): Boolean = target.trim().lowercase().let { it.startsWith("http://") || it.startsWith("https://") }

fun boundedLinkTarget(target: String, limit: Int = 160): String {
    val trimmed = target.trim()
    if (trimmed.length <= limit) return trimmed
    val head = (limit - 16).coerceAtLeast(8)
    return trimmed.take(head) + "\u2026" + trimmed.takeLast(12)
}

@Composable
fun MarkdownLinkDialog(url: String?, onDismiss: () -> Unit, onOpen: (String) -> Unit, onCopy: (String) -> Unit) {
    val target = url?.let(::linkTarget)
    LaunchedEffect(url) {
        if (url != null && target == null) onDismiss()
    }
    if (target == null) return
    val canOpen = canOpenLink(target)
    Ungated {
        AlertDialog(
            onDismissRequest = onDismiss,
            modifier = Modifier.veiled().testTag("mdLinkDialog"),
            containerColor = Palette.surface,
            title = { Text(stringResource(if (canOpen) R.string.markdown_link_open_title else R.string.markdown_link_title)) },
            text = {
                Text(
                    boundedLinkTarget(target),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.testTag("mdLinkTarget"),
                )
            },
            confirmButton = {
                if (canOpen) {
                    TextButton(onClick = { onDismiss(); onOpen(target) }, modifier = Modifier.testTag("mdLinkOpen")) { Text(stringResource(R.string.vault_open)) }
                } else {
                    TextButton(onClick = { onDismiss(); onCopy(target) }, modifier = Modifier.testTag("mdLinkCopy")) { Text(stringResource(R.string.markdown_link_copy)) }
                }
            },
            dismissButton = { TextButton(onClick = onDismiss, modifier = Modifier.testTag("mdLinkCancel")) { Text(stringResource(R.string.entry_cancel)) } },
        )
    }
}

fun openWebLink(context: Context, url: String): Boolean {
    val app = TesseraApplication.of(context)
    val target = linkTarget(url) ?: return false
    app.expectingReturn = true
    val opened = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, target.toUri())) }.isSuccess
    if (!opened) app.expectingReturn = false
    return opened
}
