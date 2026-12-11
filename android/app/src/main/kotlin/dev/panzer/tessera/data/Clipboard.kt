package dev.panzer.tessera.data

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle

object Clipboard {
    const val CLEAR_AFTER_MILLIS = 30_000L
    private const val LABEL = "Tessera"
    private val handler = Handler(Looper.getMainLooper())
    private var generation = 0

    fun copied(label: String, sensitive: Boolean): String =
        if (sensitive) "$label copied · clears in ${CLEAR_AFTER_MILLIS / 1000} s" else "$label copied"

    fun copy(context: Context, text: String, sensitive: Boolean) {
        val manager = context.getSystemService(ClipboardManager::class.java)
        val clip = ClipData.newPlainText("$LABEL ${++generation}", text)
        if (sensitive) {
            clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        }
        manager.setPrimaryClip(clip)
        if (sensitive) {
            val ours = generation
            handler.postDelayed({
                val label = manager.primaryClipDescription?.label?.toString()
                if (ours == generation && label == "$LABEL $ours") manager.clearPrimaryClip()
            }, CLEAR_AFTER_MILLIS)
        }
    }
}
