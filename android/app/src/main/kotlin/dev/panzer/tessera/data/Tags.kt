package dev.panzer.tessera.data

import android.content.Context
import androidx.annotation.StringRes
import dev.panzer.tessera.R
import uniffi.tessera.Tag

object Tags {
    @StringRes
    fun name(tag: Tag): Int = when (tag) {
        Tag.NOTE -> R.string.tag_note
        Tag.CARD -> R.string.tag_card
        Tag.SSH -> R.string.tag_ssh
        Tag.WIFI -> R.string.tag_wifi
        Tag.APP -> R.string.tag_app
        Tag.TOTP -> R.string.tag_totp
        Tag.PASSKEY -> R.string.tag_passkey
        Tag.FILES -> R.string.tag_files
    }

    fun label(context: Context, tag: Tag): String = context.getString(name(tag))

    fun matches(tag: Tag, needle: String, localized: String? = null): Boolean =
        needle.length >= 2 && (words(english(tag)) + localized?.let(::words).orEmpty() + extra(tag)).any { it.startsWith(needle) }

    private fun english(tag: Tag): String = when (tag) {
        Tag.NOTE -> "Note"
        Tag.CARD -> "Card"
        Tag.SSH -> "SSH key"
        Tag.WIFI -> "Wi-Fi"
        Tag.APP -> "App"
        Tag.TOTP -> "2FA"
        Tag.PASSKEY -> "Passkey"
        Tag.FILES -> "Files"
    }

    private fun extra(tag: Tag): List<String> = when (tag) {
        Tag.TOTP -> listOf("totp")
        Tag.FILES -> listOf("attachments")
        else -> emptyList()
    }

    private fun words(label: String): List<String> {
        val lower = label.lowercase()
        return listOf(lower, lower.replace("-", "")) + lower.split(' ')
    }
}
