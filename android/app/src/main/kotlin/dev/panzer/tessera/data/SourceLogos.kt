package dev.panzer.tessera.data

import dev.panzer.tessera.R

/** Bundled logo fallbacks for every import source. Installed browsers use their app icon instead when available. */
object SourceLogos {
    val icons: Map<String, Int> = mapOf(
        "tessera" to R.drawable.ic_source_tessera,
        "keepassxc" to R.drawable.ic_source_keepassxc,
        "1password" to R.drawable.ic_source_1password,
        "bitwarden" to R.drawable.ic_source_bitwarden,
        "apple" to R.drawable.ic_source_apple,
        "chrome" to R.drawable.ic_source_chrome,
        "chromium" to R.drawable.ic_source_chromium,
        "firefox" to R.drawable.ic_source_firefox,
        "librewolf" to R.drawable.ic_source_librewolf,
        "brave" to R.drawable.ic_source_brave,
        "vivaldi" to R.drawable.ic_source_vivaldi,
        "edge" to R.drawable.ic_source_edge,
        "opera" to R.drawable.ic_source_opera,
        "samsung-internet" to R.drawable.ic_source_samsung_internet,
        "duckduckgo" to R.drawable.ic_source_duckduckgo,
        "vanadium" to R.drawable.ic_source_vanadium,
    )

    fun icon(key: String): Int? = icons[key]
}
