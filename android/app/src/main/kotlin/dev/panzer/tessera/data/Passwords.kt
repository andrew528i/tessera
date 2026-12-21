package dev.panzer.tessera.data

internal fun String.passwordLength(): Int = codePointCount(0, length)
