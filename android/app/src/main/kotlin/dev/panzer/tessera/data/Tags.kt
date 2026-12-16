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
}
