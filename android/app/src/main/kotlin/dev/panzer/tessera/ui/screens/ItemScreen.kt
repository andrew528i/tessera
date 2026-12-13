package dev.panzer.tessera.ui.screens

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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.CARD_NUMBER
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
                }.onSuccess { onMessage("Saved ${attachment.name}") }.onFailure { onMessage(describe(it)) }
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
                    if (size != null && size > MAX_ATTACHMENT_BYTES) throw IllegalArgumentException("Files up to 10 MB can be attached")
                    val data = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
                    if (data.size > MAX_ATTACHMENT_BYTES) {
                        data.fill(0)
                        throw IllegalArgumentException("Files up to 10 MB can be attached")
                    }
                    val name = shown ?: "file"
                    vault.attach(id, name, data)
                    data.fill(0)
                    item = vault.item(id)
                    name
                }.onSuccess { onMessage("Attached $it") }.onFailure { onMessage(describe(it)) }
                attaching = false
            }
        }
    }

    fun copy(label: String, value: String, sensitive: Boolean) {
        view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, sensitive)
        vault.markUsed(id)
        onMessage(Clipboard.copied(label, sensitive))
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
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onBack, tag = "back")
            Spacer(Modifier.weight(1f))
            IconAction(Icons.Rounded.Edit, "Edit", onEdit, tint = Palette.accent, tag = "edit")
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Avatar(current.entry.title, size = 64.dp, websites = current.entry.urls)
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(current.entry.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.headlineMedium, color = Palette.text, modifier = Modifier.testTag("title"))
                    Text(
                        listOfNotNull(kindNames[kind], current.entry.groupName ?: "General").joinToString("  ·  "),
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
                            FieldRow(
                                label = spec.label,
                                value = field.value,
                                protected = field.protected,
                                monospace = spec.monospace,
                                onCopy = { copy(spec.label, field.value, field.protected) },
                                modifier = Modifier.testTag("field:${spec.name}"),
                                masked = if (spec.name == CARD_NUMBER && field.value.length > 4) "•••• " + field.value.filter(Char::isDigit).takeLast(4) else "••••••••••••",
                            )
                        }
                        code?.let { totp ->
                            if (ordered.isNotEmpty()) Divider()
                            TotpRow(totp) { copy("One-time code", totp.code, true) }
                        }
                        if (code == null && totpBroken) {
                            if (ordered.isNotEmpty()) Divider()
                            FieldRow("One-time code", "The 2FA secret is not valid. Edit the entry to fix it.", protected = false, onCopy = null, modifier = Modifier.testTag("totpBroken"))
                        }
                        passkey?.let { shown ->
                            if (ordered.isNotEmpty() || code != null) Divider()
                            FieldRow("Passkey", shown, protected = false, onCopy = null, modifier = Modifier.testTag("field:passkey"))
                        }
                    }
                }
            }
            if (urls.isNotEmpty()) {
                Column {
                    SectionLabel("Websites")
                    Panel {
                        Column {
                            urls.forEachIndexed { index, url ->
                                if (index > 0) Divider()
                                FieldRow(
                                    label = Uri.parse(if ("://" in url) url else "https://$url").host ?: url,
                                    value = url,
                                    protected = false,
                                    onCopy = { copy("Website", url, false) },
                                    onClick = {
                                        val target = if ("://" in url) url else "https://$url"
                                        val app = TesseraApplication.of(context)
                                        app.expectingReturn = true
                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(target))) }.onFailure {
                                            app.expectingReturn = false
                                            onMessage("No app on this phone can open $target")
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
                    SectionLabel("Apps")
                    Panel {
                        Column {
                            apps.forEachIndexed { index, app ->
                                if (index > 0) Divider()
                                val name = Matcher.title(context, Target(null, app))
                                FieldRow(
                                    label = app,
                                    value = name,
                                    protected = false,
                                    onCopy = { copy("App", app, false) },
                                    onClick = {
                                        val launch = context.packageManager.getLaunchIntentForPackage(app)
                                        if (launch == null) {
                                            onMessage("$name is not installed on this phone")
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
                    SectionLabel("More")
                    Panel {
                        Column {
                            custom.forEachIndexed { index, field ->
                                if (index > 0) Divider()
                                val name = label(field.name, kind)
                                FieldRow(name, field.value, field.protected, onCopy = { copy(name, field.value, field.protected) })
                            }
                        }
                    }
                }
            }
            Column {
                SectionLabel("Files")
                Panel {
                    Column {
                        current.attachments.forEach { file ->
                            FieldRow(
                                label = file.name,
                                value = formatSize(file.size),
                                protected = false,
                                onCopy = null,
                                onClick = {
                                    saving = file
                                    TesseraApplication.of(context).expectingReturn = true
                                    save.launch(file.name)
                                },
                                modifier = Modifier.testTag("file:${file.name}"),
                                trailing = {
                                    IconAction(Icons.Rounded.Download, "Save ${file.name}", onClick = {
                                        saving = file
                                        TesseraApplication.of(context).expectingReturn = true
                                        save.launch(file.name)
                                    }, tint = Palette.accent)
                                    IconAction(Icons.Rounded.DeleteOutline, "Remove ${file.name}", onClick = { removing = file }, tint = Palette.muted, tag = "removeFile:${file.name}")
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
                            Text(if (attaching) "Attaching…" else "Attach a file", color = Palette.accent, style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }
            Text(
                "Edited " + ago(current.entry.modified.toLong(), now),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.faint,
            )
            Row {
                if (current.history > 0u) {
                    QuietButton(if (loadingHistory) "Loading history…" else "History (${current.history})", onClick = {
                        if (loadingHistory) return@QuietButton
                        loadingHistory = true
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.history(id) }.onSuccess { history = it }.onFailure { onMessage(describe(it)) }
                            loadingHistory = false
                        }
                    }, tag = "history")
                }
                Spacer(Modifier.weight(1f))
                QuietButton("Move to trash", onClick = { confirmTrash = true }, color = Palette.danger, tag = "trash")
            }
        }
    }

    if (confirmTrash) {
        Ungated {
            AlertDialog(
                onDismissRequest = { confirmTrash = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("Move to trash?") },
                text = { Text("It stays in the trash for 30 days and can be restored from Settings → Trash.") },
                confirmButton = {
                    TextButton(onClick = {
                        confirmTrash = false
                        scope.launch(Dispatchers.Main.immediate) {
                            val title = current.entry.title
                            runCatching { vault.trash(id) }
                                .onSuccess {
                                    onBack()
                                    onUndoable("$title moved to trash") { vault.restore(id) }
                                }
                                .onFailure { onMessage(describe(it)) }
                        }
                    }, modifier = Modifier.testTag("confirmTrash")) { Text("Move to trash", color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { confirmTrash = false }) { Text("Cancel") } },
            )
        }
    }

    restoring?.let { version ->
        Ungated {
            AlertDialog(
                onDismissRequest = { restoring = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("Restore this version?") },
                text = { Text("The entry goes back to how it was then. The current version stays in the history.", color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        restoring = null
                        history = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.revert(id, version) }
                                .onSuccess { onMessage("Restored") }
                                .onFailure { onMessage(describe(it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRestore")) { Text("Restore") }
                },
                dismissButton = { TextButton(onClick = { restoring = null }) { Text("Cancel") } },
            )
        }
    }

    removing?.let { file ->
        Ungated {
            AlertDialog(
                onDismissRequest = { removing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("Remove ${file.name}?") },
                text = { Text("Your other devices remove it too when they sync.", color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        removing = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching {
                                vault.detach(id, file.id)
                                item = vault.item(id)
                            }.onSuccess { onMessage("Removed ${file.name}") }.onFailure { onMessage(describe(it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRemoveFile")) { Text("Remove", color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel") } },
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
                    Text("Earlier versions", style = MaterialTheme.typography.titleLarge, color = Palette.text)
                    Text(
                        sheetNote ?: "Tap a value to copy it",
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
                                    if (differs.isEmpty()) "Same as now" else "Different from now: " + differs.joinToString(", ") { if (it == TITLE) "Title" else label(it, kind) },
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = if (differs.isEmpty()) Palette.faint else Palette.warning,
                                    modifier = Modifier.padding(horizontal = 18.dp),
                                )
                                shown.forEach { field ->
                                    val name = if (field.name == TITLE) "Title" else label(field.name, kind)
                                    FieldRow(
                                        if (field.name in differs) "$name · was this" else name,
                                        field.value,
                                        field.protected,
                                        onCopy = {
                                            view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
                                            Clipboard.copy(context, field.value, field.protected)
                                            sheetNote = Clipboard.copied(name, field.protected)
                                        },
                                    )
                                }
                                if (differs.isNotEmpty()) QuietButton("Restore this version", onClick = { restoring = version })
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
            Text("One-time code", style = MaterialTheme.typography.labelMedium, color = Palette.muted)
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
            Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy One-time code", tint = Palette.accent)
        }
    }
}

private const val MAX_ATTACHMENT_BYTES = 10L * 1024 * 1024

private fun formatSize(bytes: ULong): String = when {
    bytes < 1024u -> "$bytes B"
    bytes < 1_048_576u -> "%.1f KiB".format(bytes.toDouble() / 1024)
    else -> "%.1f MiB".format(bytes.toDouble() / 1_048_576)
}
