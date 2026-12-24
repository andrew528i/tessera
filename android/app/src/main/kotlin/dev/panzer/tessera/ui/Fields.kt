package dev.panzer.tessera.ui

import android.content.Context
import androidx.annotation.StringRes
import androidx.compose.ui.text.input.KeyboardType
import dev.panzer.tessera.R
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
const val MARKDOWN_OPTION = "option.markdown"
const val MARKDOWN_ON = "on"
const val MARKDOWN_OFF = "off"
const val MARKDOWN_DETECTED = "auto"
const val CARD_HOLDER = "card.holder"
const val CARD_NUMBER = "card.number"
const val CARD_EXPIRY = "card.expiry"
const val CARD_CVV = "card.cvv"
const val CARD_PIN = "card.pin"
val CARD_FIELDS = listOf(CARD_NUMBER, CARD_HOLDER, CARD_EXPIRY, CARD_CVV, CARD_PIN)
const val BILLING_NAME = "card.billing.name"
const val BILLING_EMAIL = "card.billing.email"
const val BILLING_PHONE = "card.billing.phone"
const val BILLING_LINE1 = "card.billing.line1"
const val BILLING_LINE2 = "card.billing.line2"
const val BILLING_CITY = "card.billing.city"
const val BILLING_REGION = "card.billing.region"
const val BILLING_POSTAL = "card.billing.postal"
const val BILLING_COUNTRY = "card.billing.country"
val BILLING_FIELDS = listOf(BILLING_NAME, BILLING_EMAIL, BILLING_PHONE, BILLING_LINE1, BILLING_LINE2, BILLING_CITY, BILLING_REGION, BILLING_POSTAL, BILLING_COUNTRY)
const val PASSKEY_RP = "passkey.rp"
const val PASSKEY_ID = "passkey.id"
const val PASSKEY_USER = "passkey.user"
const val PASSKEY_NAME = "passkey.name"
const val PASSKEY_KEY = "passkey.key"

data class FieldSpec(
    val name: String,
    @StringRes val label: Int,
    val secret: Boolean = false,
    val multiline: Boolean = false,
    val monospace: Boolean = false,
    val keyboard: KeyboardType = KeyboardType.Text,
)

private val notes = FieldSpec(NOTES, R.string.field_notes, multiline = true)

val kindFields: Map<Kind, List<FieldSpec>> = mapOf(
    Kind.LOGIN to listOf(
        FieldSpec(USERNAME, R.string.field_username, keyboard = KeyboardType.Email),
        FieldSpec(PASSWORD, R.string.field_password, secret = true),
        FieldSpec(URLS, R.string.field_websites, multiline = true, keyboard = KeyboardType.Uri),
        FieldSpec(TOTP, R.string.field_totp_secret, secret = true),
        notes,
    ),
    Kind.NOTE to listOf(FieldSpec(NOTES, R.string.field_note, multiline = true), FieldSpec(URLS, R.string.field_websites, multiline = true, keyboard = KeyboardType.Uri)),
    Kind.CARD to listOf(
        FieldSpec(CARD_HOLDER, R.string.field_card_holder),
        FieldSpec(CARD_NUMBER, R.string.field_card_number, secret = true, monospace = true, keyboard = KeyboardType.Number),
        FieldSpec(CARD_EXPIRY, R.string.field_card_expiry, monospace = true, keyboard = KeyboardType.Number),
        FieldSpec(CARD_CVV, R.string.field_card_cvv, secret = true, monospace = true, keyboard = KeyboardType.NumberPassword),
        FieldSpec(CARD_PIN, R.string.field_card_pin, secret = true, monospace = true, keyboard = KeyboardType.NumberPassword),
        FieldSpec(BILLING_NAME, R.string.field_billing_name),
        FieldSpec(BILLING_EMAIL, R.string.field_billing_email, keyboard = KeyboardType.Email),
        FieldSpec(BILLING_PHONE, R.string.field_billing_phone, keyboard = KeyboardType.Phone),
        FieldSpec(BILLING_LINE1, R.string.field_billing_line1),
        FieldSpec(BILLING_LINE2, R.string.field_billing_line2),
        FieldSpec(BILLING_CITY, R.string.field_billing_city),
        FieldSpec(BILLING_REGION, R.string.field_billing_region),
        FieldSpec(BILLING_POSTAL, R.string.field_billing_postal),
        FieldSpec(BILLING_COUNTRY, R.string.field_billing_country),
        FieldSpec(URLS, R.string.field_websites, multiline = true, keyboard = KeyboardType.Uri),
        notes,
    ),
    Kind.SSH to listOf(
        FieldSpec("ssh.public", R.string.field_ssh_public, multiline = true, monospace = true),
        FieldSpec("ssh.private", R.string.field_ssh_private, secret = true, multiline = true, monospace = true),
        FieldSpec("ssh.passphrase", R.string.field_ssh_passphrase, secret = true),
        notes,
    ),
)

val kindNames: Map<Kind, Int> = mapOf(
    Kind.LOGIN to R.string.kind_login,
    Kind.NOTE to R.string.kind_note,
    Kind.CARD to R.string.kind_card,
    Kind.SSH to R.string.kind_ssh,
)

fun label(context: Context, name: String, kind: Kind): String =
    (kindFields[kind]?.firstOrNull { it.name == name } ?: kindFields.values.flatten().firstOrNull { it.name == name })
        ?.let { context.getString(it.label) }
        ?: name.removePrefix(CUSTOM)

fun spacedCode(code: String): String = code.chunked((code.length + 1) / 2).joinToString(" ")

fun fieldsOf(kind: Kind, tags: List<Tag> = emptyList()): List<FieldSpec> = kindFields.getValue(kind).map {
    if (it.name == USERNAME && Tag.WIFI in tags) it.copy(label = R.string.field_network, keyboard = KeyboardType.Text) else it
}

fun quickFields(kind: Kind, tags: List<Tag> = emptyList()): List<FieldSpec> = fieldsOf(kind, tags).filter { !it.multiline && it.name != TOTP && it.name !in BILLING_FIELDS }
