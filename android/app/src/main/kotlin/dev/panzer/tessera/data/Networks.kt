package dev.panzer.tessera.data

import uniffi.tessera.Entry
import uniffi.tessera.Tag

object Networks {
    private const val PREFIX = "Wi-Fi "
    const val UNNAMED = "Wi-Fi network"
    const val SETTINGS = "com.android.settings"

    fun title(network: String): String = if (network.isEmpty()) UNNAMED else PREFIX + network

    fun named(entry: Entry): String? =
        entry.username?.takeIf { it.isNotEmpty() } ?: entry.title.takeIf { it.startsWith(PREFIX) && it != UNNAMED }?.removePrefix(PREFIX)

    fun matches(entry: Entry, network: String): Boolean = Tag.WIFI in entry.tags && network.isNotEmpty() && named(entry) == network

    fun unnamed(entries: List<Entry>): List<Pair<Entry, String>> = entries
        .filter { Tag.WIFI in it.tags && it.username.isNullOrEmpty() }
        .mapNotNull { entry -> named(entry)?.let { entry to it } }
}
