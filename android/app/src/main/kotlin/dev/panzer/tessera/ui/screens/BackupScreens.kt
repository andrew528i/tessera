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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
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
import uniffi.tessera.ImportResult

class PickedBackup(val name: String, val data: ByteArray, val created: Long)

class NotABackup(message: String) : Exception(message)

suspend fun readBackup(context: Context, uri: Uri): PickedBackup = withContext(Dispatchers.IO) {
    val resolver = context.contentResolver
    val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "backup"
    val data = resolver.openInputStream(uri)?.use { it.readBytes() } ?: throw NotABackup("The file could not be read")
    val created = TesseraApplication.of(context).vault.backupCreated(data)
    if (created == null) {
        data.fill(0)
        throw NotABackup("$name is not a Tessera backup")
    }
    PickedBackup(name, data, created)
}

fun backupDate(context: Context, created: Long): String =
    DateUtils.formatDateTime(context, created, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME)

fun importSummary(result: ImportResult): String {
    val parts = listOfNotNull(
        result.added.takeIf { it > 0u }?.let { "added ${entries(it.toInt())}" },
        result.merged.takeIf { it > 0u }?.let { "updated $it" },
        result.skipped.takeIf { it > 0u }?.let { "$it already here" },
    )
    return if (parts.isEmpty()) "The backup holds nothing new" else parts.joinToString(", ").replaceFirstChar { it.uppercase() }
}

private fun entries(count: Int) = if (count == 1) "1 entry" else "$count entries"

private fun backupFileName() = "tessera-${LocalDate.now()}.tessera"

@Composable
fun BackupSettings(onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var exporting by remember { mutableStateOf(false) }
    var pending by remember { mutableStateOf<ByteArray?>(null) }
    var importing by remember { mutableStateOf<PickedBackup?>(null) }
    var resetting by remember { mutableStateOf(false) }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val data = pending ?: return@rememberLauncherForActivityResult
        pending = null
        if (uri == null) {
            data.fill(0)
            return@rememberLauncherForActivityResult
        }
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                withContext(Dispatchers.IO) { context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(data) } ?: error("The file could not be written") }
            }.onSuccess { onMessage("Backup saved. It opens with your current master password.") }.onFailure { onMessage(describe(it)) }
            data.fill(0)
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { readBackup(context, uri) }.onSuccess { importing = it }.onFailure { onMessage(describe(it)) }
        }
    }

    Column {
        SectionLabel("Backup")
        Panel {
            Column {
                SettingRow(
                    "Export an encrypted backup",
                    "One file with every entry, group, file and earlier version, locked with your master password",
                    onClick = { exporting = true },
                    tag = "exportBackup",
                )
                Divider()
                SettingRow(
                    "Import a backup",
                    "Add the entries of a backup file to this vault",
                    onClick = {
                        app.expectingReturn = true
                        pick.launch(arrayOf("*/*"))
                    },
                    tag = "importBackup",
                )
            }
        }
    }
    Column {
        SectionLabel("This phone")
        Panel {
            SettingRow(
                "Reset Tessera",
                "Take this phone out of the vault and clear Tessera's own data. Other apps and files stay as they are",
                onClick = { resetting = true },
                tag = "resetPhone",
                color = Palette.danger,
            )
        }
    }

    if (exporting) {
        PasswordDialog(
            title = "Export a backup",
            text = "The backup holds everything in this vault and opens with the master password you enter now. Keep it somewhere only you can reach.",
            action = "Export",
            busyAction = "Encrypting…",
            tag = "export",
            run = { password -> app.vault.exportBackup(password) },
            onDone = { data ->
                exporting = false
                if (data != null) {
                    pending = data
                    app.expectingReturn = true
                    save.launch(backupFileName())
                }
            },
        )
    }
    importing?.let { picked ->
        PasswordDialog(
            title = "Import a backup",
            text = "${picked.name}, made ${backupDate(context, picked.created)}. Its entries are added to this vault and reach your other devices. Nothing here is deleted, and newer changes are kept.",
            action = "Import",
            busyAction = "Importing…",
            tag = "import",
            label = "Master password of the backup",
            run = { password -> app.vault.importBackup(picked.data, password) },
            onDone = { result ->
                picked.data.fill(0)
                importing = null
                if (result != null) onMessage(importSummary(result))
            },
        )
    }
    if (resetting) {
        ResetDialog(
            onExport = {
                resetting = false
                exporting = true
            },
            onDone = { resetting = false },
        )
    }
}

@Composable
private fun <T> PasswordDialog(
    title: String,
    text: String,
    action: String,
    busyAction: String,
    tag: String,
    run: suspend (String) -> T,
    onDone: (T?) -> Unit,
    label: String = "Master password",
) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun confirm() {
        if (busy || password.isEmpty()) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { run(password) }.onSuccess { onDone(it) }.onFailure { error = describe(it) }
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
            dismissButton = { TextButton(onClick = { onDone(null) }, enabled = !busy) { Text("Cancel") } },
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
                error = describe(it)
                busy = false
            }
        }
    }

    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text("Reset Tessera?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (alone) {
                        Text(
                            "This phone is the only device of this vault, so its passwords will be gone for good unless you export a backup first. Only Tessera's data is cleared, nothing else on the phone.",
                            color = Palette.danger,
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.testTag("resetAlone"),
                        )
                        QuietButton("Export a backup first", onClick = onExport, tag = "resetExport")
                    } else {
                        Text(
                            "Tessera on this phone leaves the vault and clears its own data. Your passwords stay on your other devices, nothing else on the phone is touched, and you can add the phone again later.",
                            color = Palette.muted,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    TesseraTextField(password, { password = it }, "Master password", secret = true, imeAction = ImeAction.Done, onDone = { confirm() }, tag = "resetPassword")
                    error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("resetError")) }
                }
            },
            confirmButton = {
                TextButton(onClick = { confirm() }, enabled = !busy && password.isNotEmpty() && others != null, modifier = Modifier.testTag("resetConfirm")) {
                    Text(if (busy) "Resetting…" else "Reset Tessera", color = Palette.danger)
                }
            },
            dismissButton = { TextButton(onClick = onDone, enabled = !busy) { Text("Cancel") } },
        )
    }
}
