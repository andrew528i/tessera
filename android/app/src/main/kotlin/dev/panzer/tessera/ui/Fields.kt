package dev.panzer.tessera.ui

import androidx.compose.ui.text.input.KeyboardType
import uniffi.tessera.Kind
import uniffi.tessera.Tag

const val TITLE = "title"
const val USERNAME = "username"
const val PASSWORD = "password"
const val URLS = "urls"
const val NOTES = "notes"
const val TOTP = "totp"
const val CUSTOM = "custom."
const val PASSKEY = "passkey."
const val CARD_NUMBER = "card.number"
const val PASSKEY_RP = "passkey.rp"
const val PASSKEY_ID = "passkey.id"
const val PASSKEY_USER = "passkey.user"
const val PASSKEY_NAME = "passkey.name"
const val PASSKEY_KEY = "passkey.key"

data class FieldSpec(
    val name: String,
    val label: String,
    val secret: Boolean = false,
    val multiline: Boolean = false,
    val monospace: Boolean = false,
    val keyboard: KeyboardType = KeyboardType.Text,
)

private val notes = FieldSpec(NOTES, "Notes", multiline = true)

val kindFields: Map<Kind, List<FieldSpec>> = mapOf(
    Kind.LOGIN to listOf(
        FieldSpec(USERNAME, "Username", keyboard = KeyboardType.Email),
        FieldSpec(PASSWORD, "Password", secret = true),
        FieldSpec(URLS, "Websites", multiline = true, keyboard = KeyboardType.Uri),
        FieldSpec(TOTP, "2FA secret", secret = true),
        notes,
    ),
    Kind.NOTE to listOf(FieldSpec(NOTES, "Note", multiline = true)),
    Kind.CARD to listOf(
        FieldSpec("card.holder", "Card holder"),
        FieldSpec(CARD_NUMBER, "Card number", secret = true, monospace = true, keyboard = KeyboardType.Number),
        FieldSpec("card.expiry", "Expiry, MM/YY"),
        FieldSpec("card.cvv", "CVV", secret = true, monospace = true, keyboard = KeyboardType.NumberPassword),
        FieldSpec("card.pin", "PIN", secret = true, monospace = true, keyboard = KeyboardType.NumberPassword),
        notes,
    ),
    Kind.SSH to listOf(
        FieldSpec("ssh.public", "Public key", multiline = true, monospace = true),
        FieldSpec("ssh.private", "Private key", secret = true, multiline = true, monospace = true),
        FieldSpec("ssh.passphrase", "Passphrase", secret = true),
        notes,
    ),
)

val kindNames: Map<Kind, String> = mapOf(
    Kind.LOGIN to "Login",
    Kind.NOTE to "Secure note",
    Kind.CARD to "Card",
    Kind.SSH to "SSH key",
)

fun label(name: String, kind: Kind): String =
    kindFields[kind]?.firstOrNull { it.name == name }?.label
        ?: kindFields.values.flatten().firstOrNull { it.name == name }?.label
        ?: name.removePrefix(CUSTOM)

fun spacedCode(code: String): String = code.chunked((code.length + 1) / 2).joinToString(" ")

fun fieldsOf(kind: Kind, tags: List<Tag> = emptyList()): List<FieldSpec> = kindFields.getValue(kind).map {
    if (it.name == USERNAME && Tag.WIFI in tags) it.copy(label = "Network", keyboard = KeyboardType.Text) else it
}

fun quickFields(kind: Kind, tags: List<Tag> = emptyList()): List<FieldSpec> = fieldsOf(kind, tags).filter { !it.multiline && it.name != TOTP }
