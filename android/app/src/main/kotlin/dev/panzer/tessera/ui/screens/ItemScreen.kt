package dev.panzer.tessera.ui.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.AttachFile
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.Features
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.maskedValue
import dev.panzer.tessera.ui.shownValue
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.Countdown
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.FieldRow
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TagLabel
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.fieldsOf
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.label
import dev.panzer.tessera.ui.spacedCode
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.ItemDetails
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException
import uniffi.tessera.Version

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ItemScreen(id: String, onBack: () -> Unit, onEdit: () -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val view = androidx.compose.ui.platform.LocalView.current
    val vault = TesseraApplication.of(context).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var item by remember { mutableStateOf<ItemDetails?>(null) }
    var code by remember { mutableStateOf<Code?>(null) }
    var totpBroken by remember { mutableStateOf(false) }
    var confirmTrash by remember { mutableStateOf(false) }
    var history by remember { mutableStateOf<List<Version>?>(null) }
    var saving by remember { mutableStateOf<AttachmentInfo?>(null) }
    var attaching by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<AttachmentInfo?>(null) }
    var restoring by remember { mutableStateOf<Version?>(null) }
    var loadingHistory by remember { mutableStateOf(false) }
    var sheetNote by remember { mutableStateOf<String?>(null) }
    val now = rememberNow()

    LaunchedEffect(id, entries) {
        runCatching { vault.item(id) }.onSuccess { item = it }.onFailure { onBack() }
    }
    LaunchedEffect(item?.entry?.hasTotp) {
        while (item?.entry?.hasTotp == true) {
            val fresh = runCatching { vault.totp(id) }
            code = fresh.getOrNull()
            totpBroken = fresh.exceptionOrNull() is TesseraException.Invalid
            delay(1000)
        }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val attachment = saving
        saving = null
        if (uri != null && attachment != null) {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    val data = vault.attachment(id, attachment)
                    context.contentResolver.openOutputStream(uri)?.use { it.write(data) }
                    data.fill(0)
                }.onSuccess { onMessage(resources.getString(R.string.item_saved_file, attachment.name)) }.onFailure { onMessage(describe(context, it)) }
            }
        }
    }
    val attach = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            attaching = true
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    val (shown, size) = context.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                        val nameColumn = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
                        val sizeColumn = cursor.getColumnIndex(android.provider.OpenableColumns.SIZE)
                        if (!cursor.moveToFirst()) null else
                            (if (nameColumn >= 0) cursor.getString(nameColumn) else null) to (if (sizeColumn >= 0 && !cursor.isNull(sizeColumn)) cursor.getLong(sizeColumn) else null)
                    } ?: (null to null)
                    if (size != null && size > MAX_ATTACHMENT_BYTES) throw IllegalArgumentException(resources.getString(R.string.item_file_limit))
                    val data = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
                    if (data.size > MAX_ATTACHMENT_BYTES) {
                        data.fill(0)
                        throw IllegalArgumentException(resources.getString(R.string.item_file_limit))
                    }
                    val name = shown ?: "file"
                    vault.attach(id, name, data)
                    data.fill(0)
                    item = vault.item(id)
                    name
                }.onSuccess { onMessage(resources.getString(R.string.item_attached_file, it)) }.onFailure { onMessage(describe(context, it)) }
                attaching = false
            }
        }
    }

    fun copy(label: String, value: String, sensitive: Boolean) {
        view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, sensitive)
        vault.markUsed(id)
        onMessage(Clipboard.copied(context, label, sensitive))
    }

    val current = item ?: return
    val kind = current.entry.kind
    val values = current.fields.associateBy { it.name }
    val ordered = fieldsOf(kind, current.entry.tags).mapNotNull { spec -> values[spec.name]?.let { spec to it } }
        .filter { it.first.name != TOTP && it.first.name != URLS }
    val custom = current.fields.filter { field ->
        field.name != TITLE && !field.name.startsWith(PASSKEY) && kindFields.values.flatten().none { it.name == field.name }
    }
    val passkey = values[PASSKEY_RP]?.value?.let { rp -> listOfNotNull(rp, values[PASSKEY_NAME]?.value?.ifEmpty { null }).joinToString("  ·  ") }
    val urls = current.entry.urls.filter { Search.app(it) == null }
    val apps = current.entry.urls.mapNotNull(Search::app).filterNot { Tag.WIFI in current.entry.tags && it == Networks.SETTINGS }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(bottom = 32.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
            Spacer(Modifier.weight(1f))
            IconAction(Icons.Rounded.Edit, stringResource(R.string.item_edit), onEdit, tint = Palette.accent, tag = "edit")
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Avatar(current.entry.title, size = 64.dp, websites = current.entry.urls)
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(current.entry.title.ifBlank { stringResource(R.string.item_untitled) }, style = MaterialTheme.typography.headlineMedium, color = Palette.text, modifier = Modifier.testTag("title"))
                    Text(
                        listOfNotNull(kindNames[kind]?.let { stringResource(it) }, current.entry.groupName ?: stringResource(R.string.entry_general)).joinToString("  ·  "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                    )
                    if (current.entry.tags.isNotEmpty()) {
                        Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            current.entry.tags.forEach { TagLabel(it) }
                        }
                    }
                }
            }
            if (ordered.isNotEmpty() || code != null || totpBroken || passkey != null) {
                Panel {
                    Column {
                        ordered.forEachIndexed { index, (spec, field) ->
                            if (index > 0) Divider()
                            val label = stringResource(spec.label)
                            FieldRow(
                                label = label,
                                value = shownValue(spec.name, field.value),
                                protected = field.protected,
                                monospace = spec.monospace,
                                onCopy = { copy(label, field.value, field.protected) },
                                modifier = Modifier.testTag("field:${spec.name}"),
                                masked = maskedValue(spec.name, field.value),
                            )
                        }
                        code?.let { totp ->
                            if (ordered.isNotEmpty()) Divider()
                            TotpRow(totp) { copy(resources.getString(R.string.item_one_time_code), totp.code, true) }
                        }
                        if (code == null && totpBroken) {
                            if (ordered.isNotEmpty()) Divider()
                            FieldRow(stringResource(R.string.item_one_time_code), stringResource(R.string.item_totp_broken), protected = false, onCopy = null, modifier = Modifier.testTag("totpBroken"))
                        }
                        passkey?.let { shown ->
                            if (ordered.isNotEmpty() || code != null) Divider()
                            FieldRow(stringResource(R.string.item_passkey), shown, protected = false, onCopy = null, modifier = Modifier.testTag("field:passkey"))
                        }
                    }
                }
            }
            if (urls.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.field_websites))
                    Panel {
                        Column {
                            urls.forEachIndexed { index, url ->
                                if (index > 0) Divider()
                                FieldRow(
                                    label = Uri.parse(if ("://" in url) url else "https://$url").host ?: url,
                                    value = url,
                                    protected = false,
                                    onCopy = { copy(resources.getString(R.string.item_website), url, false) },
                                    onClick = {
                                        val target = if ("://" in url) url else "https://$url"
                                        val app = TesseraApplication.of(context)
                                        app.expectingReturn = true
                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(target))) }.onFailure {
                                            app.expectingReturn = false
                                            onMessage(resources.getString(R.string.item_no_app_for_link, target))
                                        }
                                    },
                                    trailing = { Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = Palette.faint, modifier = Modifier.padding(end = 12.dp).size(18.dp)) },
                                )
                            }
                        }
                    }
                }
            }
            if (apps.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.item_apps))
                    Panel {
                        Column {
                            apps.forEachIndexed { index, app ->
                                if (index > 0) Divider()
                                val name = Matcher.title(context, Target(null, app))
                                FieldRow(
                                    label = app,
                                    value = name,
                                    protected = false,
                                    onCopy = { copy(resources.getString(R.string.item_app), app, false) },
                                    onClick = {
                                        val launch = context.packageManager.getLaunchIntentForPackage(app)
                                        if (launch == null) {
                                            onMessage(resources.getString(R.string.item_app_not_installed, name))
                                        } else {
                                            TesseraApplication.of(context).expectingReturn = true
                                            context.startActivity(launch)
                                        }
                                    },
                                    trailing = { Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = Palette.faint, modifier = Modifier.padding(end = 12.dp).size(18.dp)) },
                                )
                            }
                        }
                    }
                }
            }
            if (custom.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.item_more))
                    Panel {
                        Column {
                            custom.forEachIndexed { index, field ->
                                if (index > 0) Divider()
                                val name = label(context, field.name, kind)
                                FieldRow(name, field.value, field.protected, onCopy = { copy(name, field.value, field.protected) })
                            }
                        }
                    }
                }
            }
            if (Features.FILES) {
                Column {
                    SectionLabel(stringResource(R.string.item_files))
                    Panel {
                        Column {
                            current.attachments.forEach { file ->
                                FieldRow(
                                    label = file.name,
                                    value = formatSize(context, file.size),
                                    protected = false,
                                    onCopy = null,
                                    onClick = {
                                        saving = file
                                        TesseraApplication.of(context).expectingReturn = true
                                        save.launch(file.name)
                                    },
                                    modifier = Modifier.testTag("file:${file.name}"),
                                    trailing = {
                                        IconAction(Icons.Rounded.Download, stringResource(R.string.item_save_file, file.name), onClick = {
                                            saving = file
                                            TesseraApplication.of(context).expectingReturn = true
                                            save.launch(file.name)
                                        }, tint = Palette.accent)
                                        IconAction(Icons.Rounded.DeleteOutline, stringResource(R.string.entry_remove_named, file.name), onClick = { removing = file }, tint = Palette.muted, tag = "removeFile:${file.name}")
                                    },
                                )
                                Divider()
                            }
                            Row(
                                Modifier.fillMaxWidth().clickable(enabled = !attaching) {
                                    TesseraApplication.of(context).expectingReturn = true
                                    attach.launch(arrayOf("*/*"))
                                }.padding(18.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                if (attaching) {
                                    CircularProgressIndicator(modifier = Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                                } else {
                                    Icon(Icons.Rounded.AttachFile, contentDescription = null, tint = Palette.accent)
                                }
                                Spacer(Modifier.width(10.dp))
                                Text(if (attaching) stringResource(R.string.item_attaching) else stringResource(R.string.item_attach_file), color = Palette.accent, style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    }
                }
            }
            Text(
                stringResource(R.string.item_edited_ago, ago(context, current.entry.modified.toLong(), now)),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.faint,
            )
            Row {
                if (current.history > 0u) {
                    QuietButton(if (loadingHistory) stringResource(R.string.item_loading_history) else stringResource(R.string.item_history, current.history.toInt()), onClick = {
                        if (loadingHistory) return@QuietButton
                        loadingHistory = true
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.history(id) }.onSuccess { history = it }.onFailure { onMessage(describe(context, it)) }
                            loadingHistory = false
                        }
                    }, tag = "history")
                }
                Spacer(Modifier.weight(1f))
                QuietButton(stringResource(R.string.item_move_to_trash), onClick = { confirmTrash = true }, color = Palette.danger, tag = "trash")
            }
        }
    }

    if (confirmTrash) {
        Ungated {
            AlertDialog(
                onDismissRequest = { confirmTrash = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_move_to_trash_question)) },
                text = { Text(stringResource(R.string.item_trash_explanation)) },
                confirmButton = {
                    TextButton(onClick = {
                        confirmTrash = false
                        scope.launch(Dispatchers.Main.immediate) {
                            val title = current.entry.title
                            runCatching { vault.trash(id) }
                                .onSuccess {
                                    onBack()
                                    onUndoable(resources.getString(R.string.item_moved_to_trash, title)) { vault.restore(id) }
                                }
                                .onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmTrash")) { Text(stringResource(R.string.item_move_to_trash), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { confirmTrash = false }) { Text(stringResource(R.string.entry_cancel)) } },
            )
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
                        history = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.revert(id, version) }
                                .onSuccess { onMessage(resources.getString(R.string.item_restored)) }
                                .onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRestore")) { Text(stringResource(R.string.item_restore)) }
                },
                dismissButton = { TextButton(onClick = { restoring = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    removing?.let { file ->
        Ungated {
            AlertDialog(
                onDismissRequest = { removing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_remove_file_question, file.name)) },
                text = { Text(stringResource(R.string.item_remove_file_explanation), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        removing = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching {
                                vault.detach(id, file.id)
                                item = vault.item(id)
                            }.onSuccess { onMessage(resources.getString(R.string.item_removed_file, file.name)) }.onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRemoveFile")) { Text(stringResource(R.string.entry_remove), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { removing = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    history?.let { versions ->
        Ungated {
            ModalBottomSheet(onDismissRequest = {
                history = null
                sheetNote = null
            }, modifier = Modifier.veiled(), containerColor = Palette.surface) {
                Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp).verticalScroll(rememberScrollState())) {
                    Text(stringResource(R.string.item_earlier_versions), style = MaterialTheme.typography.titleLarge, color = Palette.text)
                    Text(
                        sheetNote ?: stringResource(R.string.item_tap_to_copy),
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (sheetNote != null) Palette.accent else Palette.muted,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                    Spacer(Modifier.height(12.dp))
                    versions.forEach { version ->
                        Panel(Modifier.padding(bottom = 12.dp)) {
                            Column(Modifier.padding(vertical = 6.dp)) {
                                Text(
                                    DateUtils.formatDateTime(context, version.millis.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME),
                                    style = MaterialTheme.typography.labelLarge,
                                    color = Palette.text,
                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 6.dp),
                                )
                                val order = listOf(TITLE) + kindFields.getValue(kind).map { it.name }
                                val shown = version.fields.filter { !it.name.startsWith(PASSKEY) }
                                    .sortedBy { field -> order.indexOf(field.name).let { if (it < 0) order.size else it } }
                                val differs = shown.filter { values[it.name]?.value != it.value }.map { it.name }.toSet() +
                                    current.fields.filter { field -> !field.name.startsWith(PASSKEY) && shown.none { it.name == field.name } }.map { it.name }
                                Text(
                                    if (differs.isEmpty()) stringResource(R.string.item_same_as_now) else stringResource(R.string.item_different_from_now, differs.joinToString(", ") { if (it == TITLE) resources.getString(R.string.field_title) else label(context, it, kind) }),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = if (differs.isEmpty()) Palette.faint else Palette.warning,
                                    modifier = Modifier.padding(horizontal = 18.dp),
                                )
                                shown.forEach { field ->
                                    val name = if (field.name == TITLE) stringResource(R.string.field_title) else label(context, field.name, kind)
                                    FieldRow(
                                        if (field.name in differs) stringResource(R.string.item_was_this, name) else name,
                                        field.value,
                                        field.protected,
                                        onCopy = {
                                            view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
                                            Clipboard.copy(context, field.value, field.protected)
                                            sheetNote = Clipboard.copied(context, name, field.protected)
                                        },
                                    )
                                }
                                if (differs.isNotEmpty()) QuietButton(stringResource(R.string.item_restore_version), onClick = { restoring = version })
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TotpRow(code: Code, onCopy: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onCopy).padding(start = 18.dp, end = 6.dp, top = 14.dp, bottom = 14.dp).testTag("totp"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.item_one_time_code), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
            Spacer(Modifier.height(4.dp))
            Text(
                spacedCode(code.code),
                fontFamily = Mono,
                fontSize = 26.sp,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                modifier = Modifier.testTag("totpCode"),
            )
        }
        Countdown(code.remaining.toLong(), code.period.toLong(), size = 34.dp)
        IconButton(onClick = onCopy) {
            Icon(Icons.Rounded.ContentCopy, contentDescription = stringResource(R.string.field_copy_named, stringResource(R.string.item_one_time_code)), tint = Palette.accent)
        }
    }
}

private const val MAX_ATTACHMENT_BYTES = 10L * 1024 * 1024

private fun formatSize(context: Context, bytes: ULong): String = when {
    bytes < 1024u -> context.getString(R.string.item_size_bytes, bytes.toLong())
    bytes < 1_048_576u -> context.getString(R.string.item_size_kib, bytes.toDouble() / 1024)
    else -> context.getString(R.string.item_size_mib, bytes.toDouble() / 1_048_576)
}
