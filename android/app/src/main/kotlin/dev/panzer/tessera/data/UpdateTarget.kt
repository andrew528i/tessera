package dev.panzer.tessera.data

import android.content.Context
import android.content.Intent
import androidx.core.net.toUri
import dev.panzer.tessera.BuildConfig

const val PLAY_STORE_ID = "dev.panzer.tessera"
const val PLAY_STORE_URL = "https://play.google.com/store/apps/details?id=$PLAY_STORE_ID"
const val RELEASES_URL = "https://github.com/andrew528i/tessera/releases"

fun newerFormatUpdateUrl(play: Boolean): String = if (play) PLAY_STORE_URL else RELEASES_URL

fun openNewerFormatUpdate(context: Context, play: Boolean = BuildConfig.FLAVOR == "play") {
    val started = if (play) runCatching {
        context.startActivity(Intent(Intent.ACTION_VIEW, "market://details?id=$PLAY_STORE_ID".toUri()))
    }.isSuccess else false
    if (!started) {
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, newerFormatUpdateUrl(play).toUri())) }
    }
}
