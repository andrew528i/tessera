package dev.panzer.tessera.ui.screens

import android.content.Intent
import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.Ungated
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
    val area: String
}

private data class ActionRow(val activity: ActivityInfo) : JournalRow {
    override val millis: Long = activity.time.toLong()
    override val area: String = activity.action
}

private data class RecordRow(val record: JournalRecord) : JournalRow {
    override val millis: Long = record.millis.toLong()
    override val area: String = record.area
}

@Composable
fun JournalScreen(onBack: () -> Unit, onMessage: (String) -> Unit, initialArea: String? = null) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var records by remember { mutableStateOf<List<JournalRecord>?>(null) }
    var actions by remember { mutableStateOf<List<ActivityInfo>>(emptyList()) }
    var area by rememberSaveable { mutableStateOf(initialArea) }
    var revision by remember { mutableIntStateOf(0) }
    var undoing by remember { mutableStateOf<ActivityInfo?>(null) }
    var preview by remember { mutableStateOf<uniffi.tessera.UndoPreview?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(revision) {
        records = withContext(Dispatchers.IO) { Diagnostics.records() }
        runCatching { app.vault.activity() }.onSuccess { actions = it }.onFailure { error = describe(context, it) }
    }
    LaunchedEffect(undoing) {
        val target = undoing ?: return@LaunchedEffect
        preview = null
        runCatching { app.vault.undoPreview(target.id) }.onSuccess { preview = it }.onFailure {
            error = describe(context, it)
            undoing = null
        }
    }

    val rows: List<JournalRow> = remember(records, actions) {
        actions.map { ActionRow(it) } + records.orEmpty().map { RecordRow(it) }
    }
    val areas = remember(rows) { rows.map { it.area }.distinct().sorted() }
    val shown = remember(rows, area) { rows.filter { area == null || it.area == area }.sortedByDescending { it.millis } }
    val time = remember { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.MEDIUM) }
    val share = stringResource(R.string.log_share)

    @Composable
    fun areaLabel(name: String): String = when (name) {
        "import" -> stringResource(R.string.activity_action_import)
        "export" -> stringResource(R.string.activity_action_export)
        else -> name
    }

    LazyColumn(
        Modifier.fillMaxSize().background(Palette.background).statusBarsPadding().navigationBarsPadding().testTag("journal"),
        contentPadding = PaddingValues(bottom = 32.dp),
    ) {
        item {
            Header(stringResource(R.string.journal_title), onBack) {
                if (rows.isNotEmpty()) {
                    IconAction(Icons.Rounded.Share, share, {
                        scope.launch {
                            val file = withContext(Dispatchers.IO) { Diagnostics.export(File(context.cacheDir, "shared"), actions) }
                            val send = Intent(Intent.ACTION_SEND)
                                .setType("text/plain")
                                .putExtra(Intent.EXTRA_STREAM, FileProvider.getUriForFile(context, "${context.packageName}.files", file))
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            context.startActivity(Intent.createChooser(send, share))
                        }
                    }, tag = "logShare")
                }
            }
        }
        item {
            Text(
                stringResource(R.string.journal_intro),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
            )
        }
        if (areas.size > 1) {
            item {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Pill(stringResource(R.string.log_all), area == null, { area = null }, tag = "logArea:all")
                    areas.forEach { name -> Pill(areaLabel(name), area == name, { area = name }, tag = "logArea:$name") }
                }
            }
        }
        if (records != null && shown.isEmpty()) {
            item {
                Text(
                    stringResource(R.string.log_empty),
                    color = Palette.muted,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp).testTag("logEmpty"),
                )
            }
        }
        itemsIndexed(shown) { index, row ->
            if (index > 0) Divider()
            when (row) {
                is ActionRow -> ActionCard(row.activity) { undoing = row.activity }
                is RecordRow -> Record(row.record, time.format(Date(row.millis)))
            }
        }
        error?.let { message ->
            item { Text(message, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(20.dp)) }
        }
    }

    undoing?.let { target ->
        val shownPreview = preview
        Ungated {
            AlertDialog(
                onDismissRequest = { if (!busy) undoing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.activity_undo_title)) },
                text = {
                    val text = if (shownPreview == null || shownPreview.undone) {
                        stringResource(R.string.activity_undo_wait)
                    } else {
                        val base = stringResource(R.string.activity_undo_text, shownPreview.entries.toInt(), shownPreview.edited.toInt())
                        val restored = if (shownPreview.restored > 0u) "\n" + stringResource(R.string.activity_undo_restored, shownPreview.restored.toInt()) else ""
                        base + restored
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
private fun ActionCard(activity: ActivityInfo, onUndo: () -> Unit) {
    val context = LocalContext.current
    val when_ = DateUtils.formatDateTime(context, activity.time.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME)
    Panel(Modifier.testTag("activity:${activity.id}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(when_, style = MaterialTheme.typography.titleMedium, color = Palette.text)
            Text(activity.device, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            Text(
                context.getString(if (activity.action == "export") R.string.activity_action_export else R.string.activity_action_import),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.text,
            )
            Text(activity.outcome, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            if (activity.action == "import") {
                if (activity.undone != null) {
                    Text(stringResource(R.string.activity_undone), style = MaterialTheme.typography.labelLarge, color = Palette.muted, modifier = Modifier.testTag("undone:${activity.id}"))
                } else {
                    QuietButton(stringResource(R.string.activity_undo), onClick = onUndo, tag = "undo:${activity.id}")
                }
            }
        }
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
