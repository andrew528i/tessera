package dev.panzer.tessera.data

object Websites {
    fun lines(text: String?): List<String> = text.orEmpty().split('\n')
}
