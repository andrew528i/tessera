package dev.panzer.tessera.data

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.PersistableBundle
import android.os.SystemClock
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import java.util.concurrent.TimeUnit

object Clipboard {
    const val CLEAR_AFTER_MILLIS = 30_000L
    private const val LABEL = "Tessera"
    private const val CLEARING = "clear-clipboard"
    internal const val CLEARS = "label"

    fun copied(context: Context, label: String, sensitive: Boolean): String =
        if (sensitive) context.getString(R.string.copied_sensitive, label, CLEAR_AFTER_MILLIS / 1000) else context.getString(R.string.copied, label)

    fun copy(context: Context, text: String, sensitive: Boolean) {
        val manager = context.getSystemService(ClipboardManager::class.java)
        val label = "$LABEL ${SystemClock.elapsedRealtimeNanos()}"
        val clip = ClipData.newPlainText(label, text)
        val cleared = sensitive || TesseraApplication.of(context).vault.isHidden()
        if (cleared) {
            clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        }
        manager.setPrimaryClip(clip)
        if (cleared) {
            WorkManager.getInstance(context).enqueueUniqueWork(
                CLEARING,
                ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<ClipboardClearer>()
                    .setInitialDelay(CLEAR_AFTER_MILLIS, TimeUnit.MILLISECONDS)
                    .setInputData(workDataOf(CLEARS to label))
                    .build(),
            )
        }
    }

    internal fun clear(context: Context, label: String?) {
        val manager = context.getSystemService(ClipboardManager::class.java)
        val current = manager.primaryClipDescription?.label?.toString()
        if (current == null || current == label) manager.clearPrimaryClip()
    }
}

class ClipboardClearer(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result {
        Clipboard.clear(applicationContext, inputData.getString(Clipboard.CLEARS))
        return Result.success()
    }
}
