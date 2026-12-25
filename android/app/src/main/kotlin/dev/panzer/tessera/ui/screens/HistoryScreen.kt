package dev.panzer.tessera.ui.screens

import android.content.Context
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.MarkdownLinkDialog
import dev.panzer.tessera.ui.NOTES
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.FieldRow
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.label
import dev.panzer.tessera.ui.openWebLink
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.Field
import uniffi.tessera.FieldChange
import uniffi.tessera.FieldChangeKind
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.Version

@Composable
fun HistoryScreen(id: String, onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var item by remember { mutableStateOf<ItemDetails?>(null) }
    var versions by remember { mutableStateOf<List<Version>?>(null) }
    var open by remember { mutableStateOf<Version?>(null) }
    var restoring by remember { mutableStateOf<Version?>(null) }

    LaunchedEffect(id, entries) {
        runCatching { vault.item(id) to vault.history(id) }
            .onSuccess { (found, earlier) ->
                item = found
                versions = earlier.sortedByDescending { it.millis }
            }
            .onFailure {
                onMessage(describe(context, it))
                onBack()
            }
    }
    BackHandler(enabled = open != null) { open = null }

    val current = item
    val shown = versions
    val opened = open
    if (current != null && opened != null) {
        VersionDetails(current, opened, onBack = { open = null }, onRestore = { restoring = opened }, onMessage = onMessage)
    } else {
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
                Text(stringResource(R.string.item_earlier_versions), style = MaterialTheme.typography.titleLarge, color = Palette.text)
            }
            if (current == null || shown == null) {
                Text(
                    stringResource(R.string.item_loading_history),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
                )
            } else {
                Versions(current, shown, onOpen = { open = it })
            }
        }
    }

    restoring?.let { version ->
        Ungated {
            AlertDialog(
                onDismissRequest = { restoring = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_restore_question)) },
                text = { Text(stringResource(R.string.item_restore_explanation), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        restoring = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.revert(id, version) }
                                .onSuccess {
                                    onMessage(resources.getString(R.string.item_restored))
                                    onBack()
                                }
                                .onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRestore")) { Text(stringResource(R.string.item_restore)) }
                },
                dismissButton = { TextButton(onClick = { restoring = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }
}

@Composable
private fun Versions(current: ItemDetails, versions: List<Version>, onOpen: (Version) -> Unit) {
    val context = LocalContext.current
    val kind = current.entry.kind
    LazyColumn(
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.testTag("versions"),
    ) {
        item(key = "now") {
            Panel {
                Column(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp).testTag("versionNow")) {
                    Text(stringResource(R.string.history_now), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                    Text(changeSummary(context, current.changes, kind), style = MaterialTheme.typography.bodyMedium, color = summaryColor(current.changes))
                }
            }
        }
        itemsIndexed(versions, key = { _, version -> "${version.millis}:${version.counter}:${version.device}" }) { index, version ->
            Panel {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clickable(role = Role.Button) { onOpen(version) }
                        .padding(horizontal = 18.dp, vertical = 12.dp)
                        .testTag("version:$index"),
                ) {
                    Text(versionTime(context, version), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                    Text(
                        changeSummary(context, version.changes, kind),
                        style = MaterialTheme.typography.bodyMedium,
                        color = summaryColor(version.changes),
                        modifier = Modifier.testTag("versionChanges:$index"),
                    )
                    Text(nowLine(context, differences(current, version), kind), style = MaterialTheme.typography.bodyMedium, color = Palette.faint)
                }
            }
        }
    }
}

@Composable
private fun VersionDetails(current: ItemDetails, version: Version, onBack: () -> Unit, onRestore: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val view = LocalView.current
    val kind = current.entry.kind
    val changes = version.changes.orEmpty().associateBy { it.name }
    val note = version.fields.firstOrNull { it.name == NOTES }?.takeIf { kind == Kind.NOTE && current.markdown && it.value.isNotBlank() }
    val fields = ordered(kind, version.fields.filter { !it.name.startsWith(PASSKEY) && it.name != TITLE && it != note })
    var noteRevealed by remember(version) { mutableStateOf(false) }
    var pendingLink by remember(version) { mutableStateOf<String?>(null) }
    val copy = { name: String, value: String, protected: Boolean ->
        view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, protected)
        onMessage(Clipboard.copied(context, name, protected))
    }
    val title = version.fields.firstOrNull { it.name == TITLE }?.value?.ifBlank { null } ?: current.entry.title
    val removed = version.changes.orEmpty().filter { it.kind == FieldChangeKind.REMOVED && !it.name.startsWith(PASSKEY) }
    val differs = differences(current, version)
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(bottom = 32.dp)
            .testTag("versionDetails"),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Row(Modifier.padding(top = 4.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Avatar(title, size = 64.dp, websites = current.entry.urls)
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(
                        title,
                        style = MaterialTheme.typography.headlineMedium,
                        color = Palette.text,
                        modifier = Modifier
                            .let { if (TITLE in changes) it.background(Palette.changed, MaterialTheme.shapes.extraSmall).padding(horizontal = 6.dp) else it }
                            .testTag(if (TITLE in changes) "changedField:$TITLE" else "versionTitle"),
                    )
                    Text(versionTime(context, version), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.padding(top = 2.dp))
                }
            }
            Text(
                changeSummary(context, version.changes, kind),
                style = MaterialTheme.typography.bodyMedium,
                color = summaryColor(version.changes),
                modifier = Modifier.testTag("versionSummary"),
            )
            if (fields.isNotEmpty() || removed.isNotEmpty()) {
                Panel {
                    Column {
                        fields.forEachIndexed { index, field ->
                            if (index > 0) Divider()
                            val name = fieldName(context, field.name, kind)
                            val change = changes[field.name]
                            FieldRow(
                                name,
                                field.value,
                                field.protected,
                                onCopy = { copy(name, field.value, field.protected) },
                                modifier = Modifier
                                    .let { if (change != null) it.background(Palette.changed) else it }
                                    .testTag(if (change != null) "changedField:${field.name}" else "versionField:${field.name}"),
                                badge = change?.let { stringResource(if (it.kind == FieldChangeKind.ADDED) R.string.history_added else R.string.history_changed) },
                            )
                        }
                        removed.forEachIndexed { index, change ->
                            if (fields.isNotEmpty() || index > 0) Divider()
                            Text(
                                stringResource(R.string.history_removed_list, fieldName(context, change.name, kind)),
                                style = MaterialTheme.typography.bodyMedium,
                                color = Palette.muted,
                                modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp).testTag("removedField:${change.name}"),
                            )
                        }
                    }
                }
            }
            note?.let { markdown ->
                val change = changes[NOTES]
                MarkdownNoteCard(
                    raw = markdown.value,
                    sensitive = markdown.protected,
                    revealed = noteRevealed,
                    onReveal = { noteRevealed = !noteRevealed },
                    onCopy = copy,
                    onLink = { pendingLink = it },
                    onTask = null,
                    modifier = Modifier.testTag(if (change != null) "changedField:$NOTES" else "versionField:$NOTES"),
                    tint = change?.let { Palette.changed },
                    badge = change?.let { stringResource(if (it.kind == FieldChangeKind.ADDED) R.string.history_added else R.string.history_changed) },
                )
            }
            Column {
                Text(nowLine(context, differs, kind), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("versionNowLine"))
                if (differs.isNotEmpty()) {
                    QuietButton(stringResource(R.string.item_restore_version), onClick = onRestore, flush = true, tag = "restoreVersion")
                }
            }
        }
    }
    MarkdownLinkDialog(
        pendingLink,
        onDismiss = { pendingLink = null },
        onOpen = { url ->
            if (!openWebLink(context, url)) onMessage(context.getString(R.string.item_no_app_for_link, url))
        },
        onCopy = { target ->
            Clipboard.copy(context, target, note?.protected == true)
            onMessage(Clipboard.copied(context, context.getString(R.string.markdown_link_title), note?.protected == true))
        },
    )
}

@Composable
private fun summaryColor(changes: List<FieldChange>?) = if (changes.isNullOrEmpty()) Palette.muted else Palette.accent

private fun versionTime(context: Context, version: Version): String =
    context.getString(
        R.string.history_until,
        DateUtils.formatDateTime(context, version.millis.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME),
    )

private fun ordered(kind: Kind, fields: List<Field>): List<Field> {
    val order = listOf(TITLE) + kindFields.getValue(kind).map { it.name }
    return fields.sortedBy { field -> order.indexOf(field.name).let { if (it < 0) order.size else it } }
}

private fun fieldName(context: Context, name: String, kind: Kind): String = when (name) {
    TITLE -> context.getString(R.string.field_title)
    MARKDOWN_OPTION -> context.getString(R.string.history_markdown)
    PASSKEY_RP, PASSKEY_CHANGE -> context.getString(R.string.item_passkey)
    else -> label(context, name, kind)
}

private fun differences(current: ItemDetails, version: Version): List<String> {
    val values = current.fields.filter { !it.name.startsWith(PASSKEY) }.associateBy { it.name }
    val earlier = version.fields.filter { !it.name.startsWith(PASSKEY) }
    val missing = current.fields.filter { field -> !field.name.startsWith(PASSKEY) && earlier.none { it.name == field.name } }
    return ordered(current.entry.kind, earlier.filter { values[it.name]?.value != it.value } + missing).map { it.name }.distinct()
}

private fun nowLine(context: Context, differs: List<String>, kind: Kind): String =
    if (differs.isEmpty()) {
        context.getString(R.string.item_same_as_now)
    } else {
        context.getString(R.string.item_different_from_now, differs.joinToString(", ") { fieldName(context, it, kind) })
    }

internal fun changeSummary(context: Context, changes: List<FieldChange>?, kind: Kind): String {
    if (changes == null) return context.getString(R.string.history_first)
    val visible = changes.filter { !it.name.startsWith(PASSKEY) || it.name == PASSKEY_RP }
    if (visible.isEmpty()) return context.getString(R.string.history_no_changes)
    return listOf(
        FieldChangeKind.CHANGED to R.string.history_changed_list,
        FieldChangeKind.ADDED to R.string.history_added_list,
        FieldChangeKind.REMOVED to R.string.history_removed_list,
    ).mapNotNull { (wanted, text) ->
        visible.filter { it.kind == wanted }.map { fieldName(context, it.name, kind) }.takeIf { it.isNotEmpty() }?.let { context.getString(text, it.joinToString(", ")) }
    }.joinToString("  ·  ")
}

private const val MARKDOWN_OPTION = "option.markdown"
private const val PASSKEY_CHANGE = "passkey"
