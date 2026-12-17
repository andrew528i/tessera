package dev.panzer.tessera.data

import android.content.Intent
import android.net.Uri
import java.time.LocalDate
import java.util.Base64

object TesseraFile {
    const val MIME = "application/vnd.tessera.vault"
    const val EXTENSION = ".tessera"

    fun exportName(date: LocalDate = LocalDate.now()): String = "tessera-$date$EXTENSION"

    fun incoming(intent: Intent?): Uri? {
        if (intent == null) return null
        val uri = when (intent.action) {
            Intent.ACTION_VIEW -> intent.data?.takeIf { it.scheme == "content" || it.scheme == "file" }
            Intent.ACTION_SEND -> intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
            else -> null
        } ?: return null
        return uri
    }

    fun route(uri: Uri): String {
        val encoded = Base64.getUrlEncoder().withoutPadding().encodeToString(uri.toString().toByteArray(Charsets.UTF_8))
        return "import?file=$encoded"
    }

    fun fromRoute(value: String?): Uri? = value?.takeIf { it.isNotBlank() }?.let {
        runCatching { Uri.parse(String(Base64.getUrlDecoder().decode(it), Charsets.UTF_8)) }.getOrNull()
    }
}
