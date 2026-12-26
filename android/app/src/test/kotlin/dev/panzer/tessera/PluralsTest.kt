package dev.panzer.tessera

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

class PluralsTest {
    private fun forms(language: String): Map<String, Set<String>> = File("src").walk()
        .filter { it.extension == "xml" && it.parentFile.name == "values-$language" }
        .flatMap { file ->
            val plurals = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file).getElementsByTagName("plurals")
            (0 until plurals.length).map { plurals.item(it) as Element }
        }
        .associate { element ->
            val items = element.getElementsByTagName("item")
            element.getAttribute("name") to (0 until items.length).map { (items.item(it) as Element).getAttribute("quantity") }.toSet()
        }

    @Test
    fun russianAndPolishCountsHaveEveryFormOfTheirLanguage() {
        for (language in listOf("ru", "pl")) {
            val found = forms(language)
            assertTrue(found.isNotEmpty())
            assertEquals(language, emptyMap<String, Set<String>>(), found.filterValues { !it.containsAll(listOf("one", "few", "many", "other")) })
        }
    }
}
