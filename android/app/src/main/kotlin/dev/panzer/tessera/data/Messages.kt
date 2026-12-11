package dev.panzer.tessera.data

import uniffi.tessera.TesseraException

fun describe(error: Throwable): String = when (error) {
    is TesseraException.WrongPassword -> "Wrong password"
    is TesseraException.Locked -> "The vault is locked"
    is TesseraException.Rekeyed -> "The master password was changed on another device. Unlock with the new one."
    is TesseraException.NotFound -> "It is no longer there"
    is TesseraException.Invalid -> error.detail.replaceFirstChar { it.uppercase() }
    is TesseraException.Network -> "Can't reach the hub. Changes stay on the phone and sync at home."
    is TesseraException.Corrupt -> "The vault data is damaged"
    is TesseraException.Internal -> error.detail.replaceFirstChar { it.uppercase() }
    is HubUnreachable -> "${error.host} is not on this network. Changes stay on the phone and sync at home."
    else -> error.message ?: error.javaClass.simpleName
}
