package dev.panzer.tessera.ui.components

import android.content.Context
import android.icu.text.DisplayContext
import android.icu.text.RelativeDateTimeFormatter
import android.icu.util.ULocale
import android.text.format.DateUtils
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import dev.panzer.tessera.R
import dev.panzer.tessera.data.SyncState
import kotlinx.coroutines.delay

private const val TICK_MILLIS = 30_000L

fun ago(context: Context, millis: Long, now: Long): String {
    val elapsed = now - millis
    if (elapsed < DateUtils.MINUTE_IN_MILLIS) return context.getString(R.string.just_now)
    if (elapsed >= DateUtils.WEEK_IN_MILLIS) return DateUtils.getRelativeTimeSpanString(millis, now, DateUtils.MINUTE_IN_MILLIS).toString()
    val (amount, unit) = when {
        elapsed < DateUtils.HOUR_IN_MILLIS -> elapsed / DateUtils.MINUTE_IN_MILLIS to RelativeDateTimeFormatter.RelativeUnit.MINUTES
        elapsed < DateUtils.DAY_IN_MILLIS -> elapsed / DateUtils.HOUR_IN_MILLIS to RelativeDateTimeFormatter.RelativeUnit.HOURS
        else -> elapsed / DateUtils.DAY_IN_MILLIS to RelativeDateTimeFormatter.RelativeUnit.DAYS
    }
    val formatter = RelativeDateTimeFormatter.getInstance(
        ULocale.forLocale(context.resources.configuration.locales[0]),
        null,
        RelativeDateTimeFormatter.Style.LONG,
        DisplayContext.CAPITALIZATION_FOR_MIDDLE_OF_SENTENCE,
    )
    return formatter.format(amount.toDouble(), RelativeDateTimeFormatter.Direction.LAST, unit)
}

fun waitingLine(context: Context, sync: SyncState): String? {
    if (sync.waiting.isEmpty()) return null
    return sync.waiting.singleOrNull()?.let { context.getString(R.string.sync_waiting_one, it) } ?: context.getString(R.string.sync_waiting_some)
}

fun offlineLine(context: Context, sync: SyncState, now: Long): String? {
    if (sync.offline.isEmpty() || sync.last <= 0) return null
    val synced = ago(context, sync.last, now)
    return sync.offline.singleOrNull()?.let { context.getString(R.string.sync_offline_one, it, synced) } ?: context.getString(R.string.sync_offline_some, synced)
}

@Composable
fun rememberNow(): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(TICK_MILLIS)
            now = System.currentTimeMillis()
        }
    }
    return now
}
