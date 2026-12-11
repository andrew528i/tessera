package dev.panzer.tessera.data

object Websites {
    fun lines(text: String?): List<String> = text.orEmpty().split('\n')

    fun normalize(text: String?): String {
        val websites = mutableListOf<String>()
        for (line in lines(text)) {
            val trimmed = line.trim()
            if (trimmed.isEmpty()) continue
            val website = if ("://" in trimmed || trimmed.startsWith("androidapp:", ignoreCase = true) || trimmed.any(Char::isWhitespace)) trimmed else "https://$trimmed"
            if (website.substringAfter("://").trim('/').isEmpty()) continue
            if (websites.none { it.equals(website, ignoreCase = true) }) websites += website
        }
        return websites.joinToString("\n")
    }
}
