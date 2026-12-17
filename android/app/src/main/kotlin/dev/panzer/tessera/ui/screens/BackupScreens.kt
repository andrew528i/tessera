package dev.panzer.tessera.ui.screens

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.Features
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import java.time.LocalDate
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.ExportFormat
import uniffi.tessera.ExportedFile
import uniffi.tessera.ImportResult

class NotABackup(message: String) : Exception(message)

fun importSummary(context: Context, result: ImportResult): String {
    val parts = listOfNotNull(
        result.added.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.backup_import_added, it.toInt(), it.toInt()) },
        result.merged.takeIf { it > 0u }?.let { context.getString(R.string.backup_import_updated, it.toInt()) },
        result.skipped.takeIf { it > 0u }?.let { context.getString(R.string.backup_import_already_here, it.toInt()) },
    )
    return if (parts.isEmpty()) context.getString(R.string.backup_import_nothing_new) else parts.joinToString(context.getString(R.string.backup_import_separator)).replaceFirstChar { it.uppercase() }
}

@Composable
fun ImportExportSettings(onMessage: (String) -> Unit, onImport: () -> Unit, onActivity: () -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var exporting by remember { mutableStateOf<ExportFormat?>(null) }
    var pending by remember { mutableStateOf<ExportedFile?>(null) }
    var resetting by remember { mutableStateOf(false) }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val exported = pending ?: return@rememberLauncherForActivityResult
        pending = null
        if (uri == null) {
            exported.data.fill(0)
            return@rememberLauncherForActivityResult
        }
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                withContext(Dispatchers.IO) {
                    context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(exported.data) }
                        ?: error(resources.getString(R.string.backup_unwritable))
                }
            }.onSuccess { onMessage(resources.getString(R.string.export_saved)) }.onFailure { onMessage(describe(context, it)) }
            exported.data.fill(0)
        }
    }

    Column {
        SectionLabel(stringResource(R.string.import_export_section))
        Panel {
            Column {
                SettingRow(
                    stringResource(R.string.import_row),
                    stringResource(R.string.import_row_subtitle),
                    onClick = {
                        app.expectingReturn = true
                        onImport()
                    },
                    tag = "importBackup",
                )
                Divider()
                SettingRow(
                    stringResource(R.string.export_row_tessera),
                    stringResource(if (Features.FILES) R.string.export_row_tessera_subtitle else R.string.backup_export_row_subtitle_without_files),
                    onClick = { exporting = ExportFormat.TESSERA_BACKUP },
                    tag = "exportBackup",
                )
                Divider()
                SettingRow(
                    stringResource(R.string.export_row_xml),
                    stringResource(R.string.export_row_xml_subtitle),
                    onClick = { exporting = ExportFormat.KEEPASS_XML },
                    tag = "exportXml",
                )
                Divider()
                SettingRow(
                    stringResource(R.string.activity_row),
                    stringResource(R.string.activity_row_subtitle),
                    onClick = onActivity,
                    tag = "activityRow",
                )
            }
        }
    }
    Column {
        SectionLabel(stringResource(R.string.backup_phone_section))
        Panel {
            SettingRow(
                stringResource(R.string.backup_reset),
                stringResource(R.string.backup_reset_subtitle),
                onClick = { resetting = true },
                tag = "resetPhone",
                color = Palette.danger,
            )
        }
    }

    exporting?.let { format ->
        ExportDialog(
            format = format,
            onDismiss = { exporting = null },
            onSave = { exported ->
                exporting = null
                pending = exported
                app.expectingReturn = true
                val name = if (format == ExportFormat.TESSERA_BACKUP) "tessera-${LocalDate.now()}.tessera" else "tessera-${LocalDate.now()}.xml"
                save.launch(name)
            },
            onMessage = onMessage,
        )
    }
    if (resetting) {
        ResetDialog(
            onExport = {
                resetting = false
                exporting = ExportFormat.TESSERA_BACKUP
            },
            onDone = { resetting = false },
        )
    }
}

@Composable
internal fun <T> PasswordDialog(
    title: String,
    text: String,
    action: String,
    busyAction: String,
    tag: String,
    run: suspend (String) -> T,
    onDone: (T?) -> Unit,
    label: String = stringResource(R.string.backup_master_password),
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun confirm() {
        if (busy || password.isEmpty()) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { run(password) }.onSuccess { onDone(it) }.onFailure { error = describe(context, it) }
            busy = false
        }
    }

    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone(null) },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(title) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(text, color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                    TesseraTextField(password, { password = it }, label, secret = true, imeAction = ImeAction.Done, onDone = { confirm() }, tag = "${tag}Password")
                    error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("${tag}Error")) }
                }
            },
            confirmButton = {
                TextButton(onClick = { confirm() }, enabled = !busy && password.isNotEmpty(), modifier = Modifier.testTag("${tag}Confirm")) {
                    Text(if (busy) busyAction else action)
                }
            },
            dismissButton = { TextButton(onClick = { onDone(null) }, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
        )
    }
}

@Composable
private fun ResetDialog(onExport: () -> Unit, onDone: () -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var others by remember { mutableStateOf<Int?>(null) }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { others = runCatching { app.vault.devices().count { !it.`this` } }.getOrDefault(0) }
    val alone = others == 0

    fun confirm() {
        if (busy || password.isEmpty()) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.reset(password) }.onSuccess { onDone() }.onFailure {
                error = describe(context, it)
                busy = false
            }
        }
    }

    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.backup_reset_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (alone) {
                        Text(
                            stringResource(R.string.backup_reset_alone),
                            color = Palette.danger,
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.testTag("resetAlone"),
                        )
                        QuietButton(stringResource(R.string.backup_reset_export_first), onClick = onExport, tag = "resetExport")
                    } else {
                        Text(
                            stringResource(R.string.backup_reset_others),
                            color = Palette.muted,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    TesseraTextField(password, { password = it }, stringResource(R.string.backup_master_password), secret = true, imeAction = ImeAction.Done, onDone = { confirm() }, tag = "resetPassword")
                    error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("resetError")) }
                }
            },
            confirmButton = {
                TextButton(onClick = { confirm() }, enabled = !busy && password.isNotEmpty() && others != null, modifier = Modifier.testTag("resetConfirm")) {
                    Text(if (busy) stringResource(R.string.backup_resetting) else stringResource(R.string.backup_reset), color = Palette.danger)
                }
            },
            dismissButton = { TextButton(onClick = onDone, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
        )
    }
}
