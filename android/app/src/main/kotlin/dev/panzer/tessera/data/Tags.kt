package dev.panzer.tessera.data

import uniffi.tessera.Tag

object Tags {
    fun label(tag: Tag): String = when (tag) {
        Tag.NOTE -> "Note"
        Tag.CARD -> "Card"
        Tag.SSH -> "SSH key"
        Tag.WIFI -> "Wi-Fi"
        Tag.APP -> "App"
        Tag.TOTP -> "2FA"
        Tag.PASSKEY -> "Passkey"
        Tag.FILES -> "Files"
    }

    fun matches(tag: Tag, needle: String): Boolean = needle.length >= 2 && words(tag).any { it.startsWith(needle) }

    private fun words(tag: Tag): List<String> {
        val label = label(tag).lowercase()
        val extra = when (tag) {
            Tag.TOTP -> listOf("totp")
            Tag.FILES -> listOf("attachments")
            else -> emptyList()
        }
        return listOf(label, label.replace("-", "")) + label.split(' ') + extra
    }
}
