package dev.panzer.tessera.ui.screens

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.rememberGroupFling
import dev.panzer.tessera.ui.components.rememberTabs
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.ActivityInfo
import uniffi.tessera.JournalRecord

private const val FOLDED_LINES = 3

private sealed interface JournalRow {
    val millis: Long
}

private data class ActionRow(val activity: ActivityInfo) : JournalRow {
    override val millis: Long = activity.time.toLong()
}

private enum class HumanKind { SyncFailed, Saved, PasskeySignedIn, PasskeySaved }

private data class HumanRow(override val millis: Long, val kind: HumanKind, val detail: String? = null) : JournalRow

private data class RecordRow(val record: JournalRecord) : JournalRow {
    override val millis: Long = record.millis.toLong()
}

private fun initialFilter(area: String?): String = when (area) {
    "import", "export", "activity" -> "import"
    "sync" -> "sync"
    "technical" -> "technical"
    else -> "all"
}

private fun humanRow(record: JournalRecord): HumanRow? = when {
    record.area == "sync" && (record.message.startsWith("failed:") || record.message.startsWith("nobody reachable:")) ->
        HumanRow(record.millis.toLong(), HumanKind.SyncFailed)
    record.area == "autofill" && record.message.startsWith("saved: ") ->
        HumanRow(record.millis.toLong(), HumanKind.Saved, record.message.removePrefix("saved: ").trim().ifEmpty { null })
    record.area == "passkey" && record.message.startsWith("signed in to ") ->
        HumanRow(record.millis.toLong(), HumanKind.PasskeySignedIn)
    record.area == "passkey" && record.message.startsWith("saved a new passkey for ") ->
        HumanRow(record.millis.toLong(), HumanKind.PasskeySaved)
    else -> null
}

private fun activityOutcome(context: Context, activity: ActivityInfo): String {
    if (activity.action == "inbox") {
        val text = activity.outcome
        Regex("^Saved \"(.*)\"$").matchEntire(text)?.groupValues?.get(1)?.let { return context.getString(R.string.autofill_saved, it) }
        Regex("^Updated the password of \"(.*)\"$").matchEntire(text)?.groupValues?.get(1)?.let { return context.getString(R.string.autofill_updated_password, it) }
        Regex("^Added the login to \"(.*)\"$").matchEntire(text)?.groupValues?.get(1)?.let { return context.getString(R.string.autofill_added_login, it) }
        Regex("^\"(.*)\" already has this password$").matchEntire(text)?.groupValues?.get(1)?.let { return context.getString(R.string.autofill_already_has_password, it) }
        return text
    }
    if (activity.action == "export") {
        val count = activity.outcome.trim().substringBefore(' ').toIntOrNull()
        return if (count != null) context.getString(R.string.activity_exported_count, count) else activity.outcome
    }
    val counts = mutableMapOf<String, Int>()
    for (part in activity.outcome.split(',')) {
        val match = Regex("""^(\d+)\s+(.+)$""").find(part.trim()) ?: continue
        counts[match.groupValues[2]] = match.groupValues[1].toIntOrNull() ?: 0
    }
    val parts = listOfNotNull(
        counts["added"]?.takeIf { it > 0 }?.let { context.resources.getQuantityString(R.plurals.import_added, it, it) },
        counts["replaced"]?.takeIf { it > 0 }?.let { context.getString(R.string.import_replaced, it) },
        counts["copied"]?.takeIf { it > 0 }?.let { context.getString(R.string.import_copied, it) },
        counts["updated"]?.takeIf { it > 0 }?.let { context.getString(R.string.import_updated, it) },
        counts["skipped"]?.takeIf { it > 0 }?.let { context.getString(R.string.import_skipped_user, it) },
        counts["copies skipped"]?.takeIf { it > 0 }?.let { context.resources.getQuantityString(R.plurals.import_duplicates, it, it) },
        counts["left in recycle bin"]?.takeIf { it > 0 }?.let { context.getString(R.string.import_recycle_left, it) },
    )
    return parts.joinToString(" · ").ifEmpty { context.getString(R.string.import_nothing) }
}

@Composable
fun JournalScreen(onBack: () -> Unit, onMessage: (String) -> Unit, initialArea: String? = null) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var records by remember { mutableStateOf<List<JournalRecord>?>(null) }
    var actions by remember { mutableStateOf<List<ActivityInfo>>(emptyList()) }
    var currentDevice by remember { mutableStateOf<String?>(null) }
    var filter by rememberSaveable { mutableStateOf(initialFilter(initialArea)) }
    var revision by remember { mutableIntStateOf(0) }
    var undoing by remember { mutableStateOf<ActivityInfo?>(null) }
    var preview by remember { mutableStateOf<uniffi.tessera.UndoPreview?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(revision) {
        records = withContext(Dispatchers.IO) { Diagnostics.records() }
        runCatching { app.vault.activity() }.onSuccess { actions = it }.onFailure { error = describe(context, it) }
        runCatching { app.vault.devices() }.onSuccess { peers -> currentDevice = peers.firstOrNull { it.`this` }?.name }
    }
    LaunchedEffect(undoing) {
        val target = undoing ?: return@LaunchedEffect
        preview = null
        runCatching { app.vault.undoPreview(target.id) }.onSuccess { preview = it }.onFailure {
            error = describe(context, it)
            undoing = null
        }
    }

    val humanRows = remember(records) {
        val seen = mutableSetOf<HumanKind>()
        records.orEmpty().mapNotNull(::humanRow).sortedByDescending { it.millis }.filter { row ->
            row.kind != HumanKind.SyncFailed || seen.add(row.kind)
        }
    }
    val allRows: List<JournalRow> = remember(actions, humanRows) {
        (actions.map { ActionRow(it) } + humanRows).sortedByDescending { it.millis }
    }
    fun rowsFor(key: String): List<JournalRow> = when (key) {
        "import" -> allRows.filter { row -> row is ActionRow && row.activity.action == "import" }
        "sync" -> allRows.filter { row -> row is HumanRow && row.kind == HumanKind.SyncFailed }
        "technical" -> records.orEmpty().map { RecordRow(it) }.sortedByDescending { it.millis }
        else -> allRows
    }
    val time = remember { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT) }
    val share = stringResource(R.string.log_share)
    val filters = listOf(
        "all" to stringResource(R.string.log_all),
        "import" to stringResource(R.string.journal_filter_imports),
        "sync" to stringResource(R.string.settings_sync_section),
        "technical" to stringResource(R.string.journal_filter_technical),
    )
    val tabs = rememberTabs(filters.map { it.first }, filter) { filter = it }

    Column(Modifier.fillMaxSize().background(Palette.background).statusBarsPadding().navigationBarsPadding().testTag("journal")) {
        Header(stringResource(R.string.journal_title), onBack) {
            if (!records.isNullOrEmpty() || actions.isNotEmpty()) {
                IconAction(Icons.Rounded.Share, share, {
                    scope.launch {
                        val file = withContext(Dispatchers.IO) { Diagnostics.export(File(context.cacheDir, Diagnostics.SHARED), actions) }
                        val send = Intent(Intent.ACTION_SEND)
                            .setType("text/plain")
                            .putExtra(Intent.EXTRA_STREAM, FileProvider.getUriForFile(context, "${context.packageName}.files", file))
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        context.startActivity(Intent.createChooser(send, share))
                    }
                }, tag = "logShare")
            }
        }
        if (records != null) {
            LazyRow(
                state = tabs.pills,
                contentPadding = PaddingValues(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(vertical = 8.dp).testTag("logAreas"),
            ) {
                items(filters, key = { it.first }) { (tag, label) ->
                    Pill(label, filter == tag, { tabs.show(tag) }, tag = "logArea:$tag")
                }
            }
            HorizontalPager(
                state = tabs.pager,
                flingBehavior = rememberGroupFling(tabs.pager),
                key = { tabs.key(it) },
                verticalAlignment = Alignment.Top,
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) { page ->
                val key = tabs.key(page)
                val shown = remember(allRows, records, key) { rowsFor(key) }
                LazyColumn(
                    Modifier.fillMaxSize().testTag(if (page == tabs.pager.currentPage) "journalRows" else "journalRows:$key"),
                    contentPadding = PaddingValues(bottom = 32.dp),
                ) {
                    if (shown.isEmpty()) {
                        item {
                            Text(
                                stringResource(R.string.log_empty),
                                color = Palette.muted,
                                style = MaterialTheme.typography.bodyMedium,
                                modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp).testTag("logEmpty"),
                            )
                        }
                    }
                    itemsIndexed(shown) { index, row ->
                        if (index > 0 && row !is ActionRow && shown[index - 1] !is ActionRow) JournalDivider()
                        when (row) {
                            is ActionRow -> ActionCard(row.activity, time.format(Date(row.millis)), currentDevice) { undoing = row.activity }
                            is HumanRow -> HumanEvent(row, time.format(Date(row.millis)))
                            is RecordRow -> Record(row.record, time.format(Date(row.millis)))
                        }
                    }
                    error?.let { message ->
                        item { Text(message, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(20.dp)) }
                    }
                }
            }
        }
    }

    undoing?.let { target ->
        val shownPreview = preview
        Ungated {
            AlertDialog(
                onDismissRequest = { if (!busy) undoing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(if (target.action == "inbox") R.string.activity_undo_inbox_title else R.string.activity_undo_title)) },
                text = {
                    val text = if (shownPreview == null || shownPreview.undone) {
                        stringResource(R.string.activity_undo_wait)
                    } else if (target.action == "inbox") {
                        when {
                            shownPreview.entries > 0u -> stringResource(R.string.activity_undo_inbox_trashed)
                            shownPreview.restored > 0u -> stringResource(R.string.activity_undo_inbox_restored)
                            else -> stringResource(R.string.activity_undo_inbox_none)
                        }
                    } else {
                        val entries = shownPreview.entries.toInt()
                        val edited = shownPreview.edited.toInt()
                        val restored = shownPreview.restored.toInt()
                        listOfNotNull(
                            if (entries > 0) pluralStringResource(R.plurals.activity_undo_text, entries, entries) else null,
                            when {
                                edited == 0 -> null
                                entries == 1 -> stringResource(R.string.activity_undo_edited_only)
                                else -> pluralStringResource(R.plurals.activity_undo_edited, edited, edited)
                            },
                            if (restored > 0) pluralStringResource(R.plurals.activity_undo_restored, restored, restored) else null,
                            when (shownPreview.groups.size) {
                                0 -> null
                                1 -> stringResource(R.string.activity_undo_group, shownPreview.groups.first())
                                else -> stringResource(R.string.activity_undo_groups, shownPreview.groups.joinToString(", "))
                            },
                        ).joinToString("\n").ifEmpty { stringResource(R.string.activity_undo_left) }
                    }
                    Text(
                        text,
                        color = Palette.muted,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.testTag("undoText"),
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            if (busy) return@TextButton
                            if (shownPreview != null && shownPreview.undone) {
                                undoing = null
                                return@TextButton
                            }
                            busy = true
                            scope.launch(Dispatchers.Main.immediate) {
                                runCatching { app.vault.undoImport(target.id) }
                                    .onSuccess { count ->
                                        onMessage(context.resources.getQuantityString(R.plurals.activity_undone_message, count.toInt(), count.toInt()))
                                        undoing = null
                                        revision++
                                    }
                                    .onFailure { error = describe(context, it); undoing = null }
                                busy = false
                            }
                        },
                        enabled = !busy && preview != null,
                        modifier = Modifier.testTag("undoConfirm"),
                    ) {
                        Text(stringResource(if (preview?.undone == true) R.string.backup_cancel else R.string.activity_undo))
                    }
                },
                dismissButton = { TextButton(onClick = { undoing = null }, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
            )
        }
    }
}

@Composable
private fun JournalDivider() {
    Box(Modifier.fillMaxWidth().padding(horizontal = 20.dp).height(1.dp).background(Palette.outline))
}

@Composable
private fun ActionCard(activity: ActivityInfo, time: String, currentDevice: String?, onUndo: () -> Unit) {
    val context = LocalContext.current
    Panel(Modifier.padding(horizontal = 20.dp, vertical = 6.dp).testTag("activity:${activity.id}")) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    context.getString(
                        when (activity.action) {
                            "export" -> R.string.activity_action_export
                            "inbox" -> R.string.activity_action_inbox
                            else -> R.string.activity_action_import
                        },
                    ),
                    style = MaterialTheme.typography.titleMedium,
                    color = Palette.text,
                )
                Spacer(Modifier.weight(1f))
                Text(time, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
            }
            if (currentDevice != null && activity.device.isNotBlank() && activity.device != currentDevice) {
                Text(activity.device, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
            }
            Text(activityOutcome(context, activity), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            if (activity.action == "import" || activity.action == "inbox") {
                if (activity.undone != null) {
                    Text(
                        stringResource(R.string.activity_undone),
                        style = MaterialTheme.typography.labelLarge,
                        color = Palette.muted,
                        modifier = Modifier.testTag("undone:${activity.id}"),
                    )
                } else {
                    Text(
                        stringResource(R.string.activity_undo),
                        style = MaterialTheme.typography.labelLarge,
                        color = Palette.accent,
                        modifier = Modifier
                            .clickable(role = Role.Button, onClick = onUndo)
                            .padding(top = 8.dp, bottom = 2.dp)
                            .testTag("undo:${activity.id}"),
                    )
                }
            }
        }
    }
}

@Composable
private fun HumanEvent(row: HumanRow, time: String) {
    val text = when (row.kind) {
        HumanKind.SyncFailed -> stringResource(R.string.journal_event_sync_failed)
        HumanKind.Saved -> row.detail ?: stringResource(R.string.journal_event_saved)
        HumanKind.PasskeySignedIn -> stringResource(R.string.journal_event_signed_in)
        HumanKind.PasskeySaved -> stringResource(R.string.journal_event_passkey_saved)
    }
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp).testTag("logEvent"),
    ) {
        Text(time, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.text,
            modifier = Modifier.padding(top = 2.dp),
        )
    }
}

@Composable
private fun Record(record: JournalRecord, time: String) {
    var open by remember(record) { mutableStateOf(false) }
    Column(
        Modifier
            .fillMaxWidth()
            .clickable { open = !open }
            .padding(horizontal = 20.dp, vertical = 10.dp)
            .testTag("logRecord"),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(record.area, style = MaterialTheme.typography.labelMedium, color = Palette.accent)
            Text(time, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        }
        Text(
            record.message,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.text,
            maxLines = if (open) Int.MAX_VALUE else FOLDED_LINES,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 2.dp),
        )
    }
}
