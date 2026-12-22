package dev.panzer.tessera.ui

fun looksMarkdown(text: String): Boolean {
    val lines = text.replace("\r\n", "\n").replace('\r', '\n').split('\n')
    for (index in lines.indices) {
        val trimmed = lines[index].trim()
        if (trimmed.isEmpty()) continue
        if (looksHeading(trimmed) || looksBullet(trimmed) || looksOrdered(trimmed) || looksQuote(trimmed) || looksFence(trimmed) || looksRule(trimmed)) return true
        if (looksInline(trimmed)) return true
        if (trimmed.contains('|') && lines.getOrNull(index + 1)?.trim()?.let(::looksTableRule) == true) return true
    }
    return false
}

private fun looksHeading(line: String): Boolean {
    val hashes = line.takeWhile { it == '#' }.length
    if (hashes !in 1..6) return false
    if (hashes >= line.length || line[hashes] != ' ') return false
    return line.substring(hashes + 1).trim().isNotEmpty()
}

private fun looksBullet(line: String): Boolean {
    for (marker in listOf("- ", "* ", "+ ")) {
        if (line.startsWith(marker) && line.substring(marker.length).trim().isNotEmpty()) return true
    }
    return false
}

private fun looksOrdered(line: String): Boolean {
    val digits = line.takeWhile { it.isAsciiDigit() }.length
    if (digits == 0 || digits > 9) return false
    val rest = line.substring(digits)
    return (rest.startsWith(". ") || rest.startsWith(") ")) && rest.substring(2).trim().isNotEmpty()
}

private fun Char.isAsciiDigit(): Boolean = this in '0'..'9'

private fun looksQuote(line: String): Boolean = line.startsWith("> ") && line.substring(2).trim().isNotEmpty()

private fun looksFence(line: String): Boolean = line.startsWith("```") || line.startsWith("~~~")

private fun looksRule(line: String): Boolean {
    val compact = line.filterNot { it.isWhitespace() }
    if (compact.length < 3) return false
    return compact.all { it == '-' } || compact.all { it == '*' } || compact.all { it == '_' }
}

private fun looksTableRule(line: String): Boolean {
    if (!line.contains('|')) return false
    val cells = line.trim('|').split('|').map { it.trim() }
    return cells.all { cell -> cell.isNotEmpty() && cell.contains('-') && cell.all { it == '-' || it == ':' } }
}

private fun looksInline(line: String): Boolean =
    looksDelimited(line, "**") || looksDelimited(line, "__") || looksDelimited(line, "~~") || looksDelimited(line, "`") || looksLink(line) || looksItalic(line, '*') || looksItalic(line, '_')

private fun looksDelimited(line: String, marker: String): Boolean {
    var rest = line
    while (true) {
        val start = rest.indexOf(marker)
        if (start < 0) return false
        val after = rest.substring(start + marker.length)
        val end = after.indexOf(marker)
        if (end < 0) return false
        val inner = after.substring(0, end)
        if (inner.isNotEmpty() && inner.trim().isNotEmpty() && inner == inner.trim()) return true
        rest = after.substring(end + marker.length)
    }
}

private fun looksItalic(line: String, marker: Char): Boolean {
    val characters = line.toCharArray()
    var index = 0
    while (index < characters.size) {
        if (characters[index] != marker || (index > 0 && characters[index - 1].isLetterOrDigit())) {
            index++
            continue
        }
        if (index + 1 >= characters.size || characters[index + 1].isWhitespace() || characters[index + 1] == marker) {
            index++
            continue
        }
        var end = index + 2
        while (end < characters.size && characters[end] != marker) end++
        if (end < characters.size && !characters[end - 1].isWhitespace() && (end + 1 >= characters.size || !characters[end + 1].isLetterOrDigit())) return true
        index++
    }
    return false
}

private fun looksLink(line: String): Boolean {
    val start = line.indexOf('[')
    if (start < 0) return false
    val after = line.substring(start + 1)
    val close = after.indexOf(']')
    if (close < 0) return false
    val target = after.substring(close + 1)
    if (!target.startsWith("(")) return false
    val end = target.indexOf(')')
    if (end < 0) return false
    return after.substring(0, close).trim().isNotEmpty() && target.substring(1, end).trim().isNotEmpty()
}
