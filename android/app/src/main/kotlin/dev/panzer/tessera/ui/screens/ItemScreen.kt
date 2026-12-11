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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.AttachFile
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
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
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.describe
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
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.label
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.delay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.ItemDetails
import uniffi.tessera.Version

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ItemScreen(id: String, onBack: () -> Unit, onEdit: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val view = androidx.compose.ui.platform.LocalView.current
    val vault = TesseraApplication.of(context).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var item by remember { mutableStateOf<ItemDetails?>(null) }
    var code by remember { mutableStateOf<Code?>(null) }
    var confirmTrash by remember { mutableStateOf(false) }
    var history by remember { mutableStateOf<List<Version>?>(null) }
    var saving by remember { mutableStateOf<AttachmentInfo?>(null) }

    LaunchedEffect(id, entries) {
        runCatching { vault.item(id) }.onSuccess { item = it }.onFailure { onBack() }
    }
    LaunchedEffect(item?.entry?.hasTotp) {
        while (item?.entry?.hasTotp == true) {
            code = runCatching { vault.totp(id) }.getOrNull()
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
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    val name = context.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                        val column = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
                        if (cursor.moveToFirst() && column >= 0) cursor.getString(column) else null
                    } ?: "file"
                    val data = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
                    vault.attach(id, name, data)
                    data.fill(0)
                    item = vault.item(id)
                }.onFailure { onMessage(describe(it)) }
            }
        }
    }

    fun copy(label: String, value: String, sensitive: Boolean) {
        view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, sensitive)
        onMessage("$label copied")
    }

    val current = item ?: return
    val kind = current.entry.kind
    val values = current.fields.associateBy { it.name }
    val ordered = kindFields.getValue(kind).mapNotNull { spec -> values[spec.name]?.let { spec to it } }
        .filter { it.first.name != TOTP && it.first.name != URLS }
    val custom = current.fields.filter { field ->
        field.name != TITLE && !field.name.startsWith(PASSKEY) && kindFields.values.flatten().none { it.name == field.name }
    }
    val passkey = values[PASSKEY_RP]?.value?.let { rp -> listOfNotNull(rp, values[PASSKEY_NAME]?.value?.ifEmpty { null }).joinToString("  ·  ") }
    val urls = current.entry.urls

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
                Avatar(current.entry.title, size = 64.dp, website = current.entry.urls.firstOrNull())
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(current.entry.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.headlineMedium, color = Palette.text, modifier = Modifier.testTag("title"))
                    Text(
                        listOfNotNull(kindNames[kind], current.entry.groupName ?: "General").joinToString("  ·  "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                    )
                }
            }
            if (ordered.isNotEmpty() || code != null || passkey != null) {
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
                            )
                        }
                        code?.let { totp ->
                            if (ordered.isNotEmpty()) Divider()
                            TotpRow(totp) { copy("Code", totp.code, true) }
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
                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(target))) }
                                    },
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
                                label = formatSize(file.size),
                                value = file.name,
                                protected = false,
                                onCopy = null,
                                onClick = {
                                    saving = file
                                    save.launch(file.name)
                                },
                            )
                            Divider()
                        }
                        Row(
                            Modifier.fillMaxWidth().clickable { attach.launch(arrayOf("*/*")) }.padding(18.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            androidx.compose.material3.Icon(Icons.Rounded.AttachFile, contentDescription = null, tint = Palette.accent)
                            Spacer(Modifier.width(10.dp))
                            Text("Attach a file", color = Palette.accent, style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }
            Text(
                if (System.currentTimeMillis() - current.entry.modified.toLong() < DateUtils.MINUTE_IN_MILLIS) "Edited just now"
                else "Edited " + DateUtils.getRelativeTimeSpanString(current.entry.modified.toLong(), System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.faint,
            )
            Row {
                if (current.history > 0u) {
                    QuietButton("History (${current.history})", onClick = {
                        scope.launch(Dispatchers.Main.immediate) { history = runCatching { vault.history(id) }.getOrNull() }
                    }, tag = "history")
                }
                Spacer(Modifier.weight(1f))
                QuietButton("Move to trash", onClick = { confirmTrash = true }, color = Palette.danger, tag = "trash")
            }
        }
    }

    if (confirmTrash) {
        AlertDialog(
            onDismissRequest = { confirmTrash = false },
            containerColor = Palette.surface,
            title = { Text("Move to trash?") },
            text = { Text("It stays in the trash for 30 days and can be restored from Settings.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmTrash = false
                    scope.launch(Dispatchers.Main.immediate) {
                        runCatching { vault.trash(id) }.onSuccess { onBack() }.onFailure { onMessage(describe(it)) }
                    }
                }, modifier = Modifier.testTag("confirmTrash")) { Text("Move to trash", color = Palette.danger) }
            },
            dismissButton = { TextButton(onClick = { confirmTrash = false }) { Text("Cancel") } },
        )
    }

    history?.let { versions ->
        ModalBottomSheet(onDismissRequest = { history = null }, containerColor = Palette.surface) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp).verticalScroll(rememberScrollState())) {
                Text("Earlier versions", style = MaterialTheme.typography.titleLarge, color = Palette.text)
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
                            version.fields.filter { it.name != TITLE && !it.name.startsWith(PASSKEY) }.forEach { field ->
                                FieldRow(label(field.name, kind), field.value, field.protected, onCopy = null)
                            }
                            QuietButton("Restore this version", onClick = {
                                history = null
                                scope.launch(Dispatchers.Main.immediate) {
                                    runCatching { vault.revert(id, version) }
                                        .onSuccess { onMessage("Restored") }
                                        .onFailure { onMessage(describe(it)) }
                                }
                            })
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
        Modifier.fillMaxWidth().clickable(onClick = onCopy).padding(horizontal = 18.dp, vertical = 14.dp).testTag("totp"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("One-time code", style = MaterialTheme.typography.labelMedium, color = Palette.muted)
            Spacer(Modifier.height(4.dp))
            val half = code.code.length / 2
            Text(
                code.code.substring(0, half) + " " + code.code.substring(half),
                fontFamily = Mono,
                fontSize = 26.sp,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                modifier = Modifier.testTag("totpCode"),
            )
        }
        Countdown(code.remaining.toLong(), code.period.toLong(), size = 34.dp)
    }
}

private fun formatSize(bytes: ULong): String = when {
    bytes < 1024u -> "$bytes B"
    bytes < 1_048_576u -> "%.1f KiB".format(bytes.toDouble() / 1024)
    else -> "%.1f MiB".format(bytes.toDouble() / 1_048_576)
}
