package dev.panzer.tessera.data

import android.content.Context
import dev.panzer.tessera.R
import uniffi.tessera.TesseraException

class SessionClosed : Exception()

fun describe(context: Context, error: Throwable): String = when (error) {
    is SessionClosed -> context.getString(R.string.error_locked)
    is TesseraException.WrongPassword -> context.getString(R.string.error_wrong_password)
    is TesseraException.Locked -> context.getString(R.string.error_locked)
    is TesseraException.Rekeyed -> context.getString(R.string.error_rekeyed)
    is TesseraException.NotFound -> context.getString(R.string.error_not_found)
    is TesseraException.Duplicate -> context.getString(R.string.error_duplicate)
    is TesseraException.Conflict -> context.getString(R.string.edit_conflict)
    is TesseraException.Invalid -> CoreMessages.describe(context, error.detail)
    is TesseraException.Network -> context.getString(R.string.error_network)
    is TesseraException.Corrupt -> context.getString(R.string.error_corrupt)
    is TesseraException.Throttled -> context.getString(R.string.error_throttled, error.seconds.toInt())
    is TesseraException.Internal -> CoreMessages.describe(context, error.detail)
    is NoPeers -> context.getString(R.string.error_no_peers)
    is FingerprintsChanged -> context.getString(error.reason)
    else -> error.message ?: error.javaClass.simpleName
}

object CoreMessages {
    private const val STORAGE = "storage: "

    val translated: Map<String, Int> = mapOf(
        "Another device is already called {}" to R.string.core_device_name_taken,
        "Connect the phone to the same Wi-Fi as the new device first" to R.string.core_connect_wifi_first,
        "counter-based HOTP codes are not supported, only time-based TOTP" to R.string.core_totp_hotp,
        "device names have 1 to {} printable characters" to R.string.core_device_name_length,
        "files are limited to {} MiB" to R.string.core_file_limit,
        "fields are limited to 64 KB" to R.string.core_field_limit,
        "entries are limited to 1 MiB" to R.string.core_entry_limit,
        "group names are limited to {} characters" to R.string.core_group_name_length,
        "group names cannot contain /" to R.string.core_group_name_slash,
        "neither device holds a vault yet" to R.string.core_neither_holds_vault,
        "only time-based TOTP codes are supported" to R.string.core_totp_time_based,
        "Remove this phone from another device" to R.string.core_remove_from_another,
        "that device holds a different vault" to R.string.core_different_vault,
        "the device list is full" to R.string.core_device_list_full,
        "the export has no secret" to R.string.core_export_no_secret,
        "the file is not downloaded yet, sync this device with another one" to R.string.core_file_not_downloaded,
        "the file is too large" to R.string.core_file_too_large,
        "the file needs a name" to R.string.core_file_needs_name,
        "the Google Authenticator export has no data" to R.string.core_authenticator_export_empty,
        "the Google Authenticator export is damaged" to R.string.core_authenticator_export_damaged,
        "the group {} already exists" to R.string.core_group_exists,
        "the group needs a name" to R.string.core_group_needs_name,
        "The master password needs at least 8 characters" to R.string.core_master_password_short,
        "the other device does not know this one" to R.string.core_unknown_device,
        "the other device is not part of the vault under its new master password" to R.string.core_not_rekeyed,
        "the pairing code is wrong or expired" to R.string.core_pairing_code_wrong,
        "the sending device restarted its history, sync again" to R.string.core_history_restarted,
        "the TOTP has no secret" to R.string.core_totp_no_secret,
        "the TOTP link is not UTF-8" to R.string.core_totp_link_encoding,
        "the TOTP period must be 1 to 300 seconds" to R.string.core_totp_period_range,
        "the TOTP period must be a number" to R.string.core_totp_period_number,
        "This doesn't look like a 2FA key. Copy the setup key from the website, or scan its QR code." to R.string.core_totp_not_a_key,
        "the TOTP secret is too short" to R.string.core_totp_secret_short,
        "the passkey id is not valid" to R.string.core_passkey_id_invalid,
        "this backup was made by a newer Tessera (format {})" to R.string.core_backup_newer,
        "this code comes from a newer Tessera, update Tessera on this device" to R.string.core_code_newer,
        "this is the code of this device, scan the code of the other one" to R.string.core_code_own,
        "this is the code of a device that already has a vault, scan the code of the new device" to R.string.core_code_has_vault,
        "this device was removed from the vault and cannot join it again" to R.string.core_device_removed,
        "this device already holds a vault" to R.string.core_device_holds_vault,
        "this device holds no vault yet" to R.string.core_device_holds_no_vault,
        "this is not a Tessera backup" to R.string.core_not_a_backup,
        "this is not a Tessera pairing link" to R.string.core_not_a_pairing_link,
        "This phone already holds a vault" to R.string.core_phone_holds_vault,
        "TOTP codes have 6 to 8 digits" to R.string.core_totp_digits_range,
        "TOTP digits must be a number" to R.string.core_totp_digits_number,
        "unlock with the master password once to sign for the vault" to R.string.core_unlock_to_sign,
        "Unlock with the master password to add a device" to R.string.core_unlock_to_add_device,
        "Open the vault with the master password to add a device" to R.string.core_add_device_ordinary,
        "Unlock with the master password to manage devices" to R.string.core_unlock_to_manage_devices,
        "unsupported TOTP algorithm" to R.string.core_totp_algorithm,
        "unsupported TOTP algorithm {}" to R.string.core_totp_algorithm_named,
        "this file holds an entry that cannot be imported" to R.string.core_import_unimportable_entry,
        "only an import can be undone" to R.string.core_undo_only_import,
        "too many entries with the same name" to R.string.core_import_too_many_same_name,
        "the file is larger than {} bytes" to R.string.core_import_file_too_large,
        "this file needs the {}" to R.string.core_import_needs_the,
        "the file holds more than {} entries" to R.string.core_import_too_many_entries,
        "this is not a readable {}" to R.string.core_import_not_readable,
        "this file needs {}" to R.string.core_import_needs,
        "this is not a readable KeePassXC XML" to R.string.core_import_xml_broken,
        "this is not a readable KeePassXC CSV" to R.string.core_import_csv_broken,
        "this is not a KeePassXC CSV export" to R.string.core_import_not_csv,
        "this is not a readable KeePassXC HTML" to R.string.core_import_html_broken,
        "this is not a readable passkey file" to R.string.core_import_passkey_broken,
        "this Bitwarden export is account-restricted and can only be opened by the Bitwarden account that made it. Export it again from Bitwarden as unencrypted JSON or as password-protected JSON" to R.string.core_import_bitwarden_restricted,
        "the Bitwarden KDF settings in this file are not supported" to R.string.core_import_bitwarden_kdf,
        "this Firefox profile has a primary password; export the logins from Firefox to a file" to R.string.core_import_firefox_primary_password,
        "The file changed since it was read; read it again" to R.string.core_import_changed,
        "entry {} is not a conflict" to R.string.core_import_not_conflict,
        "the hidden password needs at least 8 characters" to R.string.core_hidden_password_short,
        "the hidden password must be different from the ordinary one" to R.string.core_hidden_password_same,
        "this vault already has a hidden space with that password" to R.string.core_hidden_already_exists,
        "devices to update before the hidden space can change: {}" to R.string.core_hidden_waiting_for_change,
        "a hidden space is deleted from the hidden space itself" to R.string.core_hidden_delete_inside,
        "every device must be updated before this save can be kept" to R.string.core_hidden_waiting_for_save,
        "this login cannot be kept while Tessera is locked yet, unlock Tessera and save it again" to R.string.core_locked_save_unlock_first,
        "Biometrics open only the ordinary space" to R.string.core_biometrics_ordinary_only,
    )

    val internal: Set<String> = setOf(
        "this vault is already in use on this device",
        "the vault cannot be removed: {}",
        "a device fingerprint is malformed",
        "a device profile is malformed",
        "a device signs its own profile",
        "a device signs only its own profile",
        "a generated password has 1 to {} bytes",
        "a login needs a username",
        "a malformed file state was offered",
        "a malformed file was offered",
        "a malformed version was offered",
        "an app name has 1 to {} printable characters",
        "an entry has no format version",
        "an entry has too many concurrent versions",
        "an entry was edited on more devices than a vault can hold",
        "an oversized device list was offered",
        "an oversized sync batch was offered",
        "a PIN has {} to {} digits",
        "a place has at most {} printable characters",
        "Argon2 iterations {} are out of range",
        "Argon2 memory {} KiB is out of range",
        "Argon2 parallelism {} is out of range",
        "Argon2 salt has a wrong length",
        "bad",
        "broken percent escape",
        "unknown value for {}",
        "cannot move the entries into the group being deleted",
        "cannot read {}: {}",
        "cannot write {}: {}",
        "codes have 4 to 10 digits",
        "file chunks are mixed up",
        "groups are created with create_group",
        "options belong to notes",
        "not an id: {}",
        "passphrases have {} to {} words",
        "passwords have {} to {} characters",
        "senders have up to {} printable characters",
        "that device offers a vault header no key of this vault signed",
        "the device key is not ML-DSA-87",
        "the entry was not loaded completely",
        "the inbox key is malformed",
        "the app icon is not a picture",
        "the app icon is too large",
        "the app package name is not valid",
        "the saved login has a bad title",
        "the saved login has a bad username",
        "the saved login has a bad password",
        "the saved login has a bad {}",
        "the saved login has no target",
        "the saved login has a bad origin",
        "the saved login has an unknown format",
        "the saved login belongs to another vault",
        "the saved login is malformed",
        "the saved login cannot be decrypted",
        "the vault has no inbox key yet",
        "this device is not in the vault",
        "the file ended early",
        "the statement is not valid for this vault",
        "the vault already has a signing key",
        "the website address is not a host name",
        "the website icon is not a tile picture",
        "the website icon is too large",
        "the website icon quality is not valid",
        "unknown field {}",
        "unsupported vault format {}",
        "opaque rows are restored from the ordinary space",
        "a hidden space is created from the ordinary space",
        "the ordinary master password is changed from the ordinary space",
        "the hidden inbox key is malformed",
        "the signature is wrong",
        "the entry has no Markdown note",
        "the line is not a checklist item",
    )

    private val patterns: List<Pair<Regex, Int>> = translated.map { (template, message) ->
        Regex(template.split("{}").joinToString("(.+)") { Regex.escape(it) }, RegexOption.IGNORE_CASE) to message
    }

    fun match(detail: String): Pair<Int, List<String>>? = patterns.firstNotNullOfOrNull { (pattern, message) ->
        pattern.matchEntire(detail.trim())?.let { message to it.groupValues.drop(1) }
    }

    fun describe(context: Context, detail: String): String = when {
        detail.startsWith(STORAGE) -> context.getString(R.string.error_storage)
        else -> match(detail)?.let { (message, values) -> context.getString(message, *values.toTypedArray()) } ?: detail.replaceFirstChar { it.uppercase() }
    }
}
