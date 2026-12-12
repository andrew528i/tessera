package dev.panzer.tessera.data

import java.net.URL
import org.json.JSONObject

object IconLinks {
    private val links = Regex("""<link\b[^>]*>""", RegexOption.IGNORE_CASE)
    private val metas = Regex("""<meta\b[^>]*>""", RegexOption.IGNORE_CASE)
    private val pictures = listOf("msapplication-tileimage", "image", "og:image")

    fun declared(html: String, page: URL): List<String> {
        data class Declared(val address: String, val apple: Boolean, val size: Int)
        val icons = links.findAll(html).mapNotNull { match ->
            val tag = match.value
            val rel = attribute(tag, "rel")?.lowercase()?.split(Regex("""\s+""")) ?: return@mapNotNull null
            val apple = rel.any { it.startsWith("apple-touch-icon") }
            if (!apple && "icon" !in rel) return@mapNotNull null
            val address = resolve(attribute(tag, "href"), page) ?: return@mapNotNull null
            Declared(address, apple, largest(attribute(tag, "sizes")))
        }.sortedWith(compareByDescending<Declared> { it.apple }.thenByDescending { it.size }).map { it.address }
        val shown = metas.findAll(html).mapNotNull { match ->
            val tag = match.value
            val kind = (attribute(tag, "name") ?: attribute(tag, "itemprop") ?: attribute(tag, "property"))?.lowercase() ?: return@mapNotNull null
            val rank = pictures.indexOf(kind).takeIf { it >= 0 } ?: return@mapNotNull null
            resolve(attribute(tag, "content"), page)?.let { rank to it }
        }.sortedBy { it.first }.map { it.second }
        return (icons + shown).distinct().toList()
    }

    fun manifest(html: String, page: URL): URL? = links.findAll(html)
        .firstOrNull { match -> attribute(match.value, "rel")?.lowercase()?.split(Regex("""\s+"""))?.contains("manifest") == true }
        ?.let { match -> resolve(attribute(match.value, "href"), page) }
        ?.let { runCatching { URL(it) }.getOrNull() }

    fun manifestIcons(json: String, manifest: URL): List<String> {
        val icons = runCatching { JSONObject(json).optJSONArray("icons") }.getOrNull() ?: return emptyList()
        return (0 until icons.length()).mapNotNull { index ->
            val icon = icons.optJSONObject(index) ?: return@mapNotNull null
            if ("monochrome" in icon.optString("purpose").lowercase()) return@mapNotNull null
            val address = resolve(icon.optString("src"), manifest) ?: return@mapNotNull null
            address to largest(icon.optString("sizes"))
        }.sortedByDescending { it.second }.map { it.first }.distinct()
    }

    fun square(width: Int, height: Int): Boolean = width * 5 >= height * 4 && height * 5 >= width * 4

    private fun attribute(tag: String, name: String): String? =
        Regex("""\b$name\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))""", RegexOption.IGNORE_CASE).find(tag)?.groupValues?.drop(1)?.firstOrNull { it.isNotEmpty() }

    private fun resolve(href: String?, base: URL): String? {
        val text = href?.trim()?.takeIf { it.isNotEmpty() && !it.startsWith("data:", ignoreCase = true) } ?: return null
        return runCatching { URL(base, text) }.getOrNull()?.takeIf { it.protocol == "https" }?.toString()
    }

    private fun largest(sizes: String?): Int =
        sizes?.lowercase()?.split(' ')?.mapNotNull { it.substringBefore('x').toIntOrNull() }?.maxOrNull() ?: 0
}
