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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.fragment.app.FragmentActivity
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.ResetAuth
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.TesseraFile
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.resetAuth
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.spacePasswordLabel
import dev.panzer.tessera.ui.components.spacePasswordReason
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.ExportedFile
import uniffi.tessera.ImportResult
import uniffi.tessera.TesseraException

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
fun ImportExportSettings(onMessage: (String) -> Unit, onImport: () -> Unit, exportOpen: Boolean, onExportOpenChange: (Boolean) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var pending by remember { mutableStateOf<ExportedFile?>(null) }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(TesseraFile.MIME)) { uri ->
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
                    null,
                    onClick = {
                        app.expectingReturn = true
                        onImport()
                    },
                    tag = "importBackup",
                )
                Divider()
                SettingRow(
                    stringResource(R.string.export_row_tessera),
                    stringResource(R.string.export_row_tessera_subtitle),
                    onClick = { onExportOpenChange(true) },
                    tag = "exportBackup",
                )
            }
        }
    }

    if (exportOpen) {
        ExportDialog(
            onDismiss = { onExportOpenChange(false) },
            onSave = { exported ->
                onExportOpenChange(false)
                pending = exported
                app.expectingReturn = true
                save.launch(TesseraFile.exportName())
            },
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
    label: String = spacePasswordLabel(),
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val throttle = rememberThrottle()

    fun confirm() {
        if (busy || password.isEmpty() || throttle.active) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { run(password) }.onSuccess { onDone(it) }.onFailure { if (!throttle.adopt(it)) error = describe(context, it) }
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
                    TesseraTextField(password, { password = it; passwordTouched = true }, label, secret = true, imeAction = if (throttle.active) ImeAction.None else ImeAction.Done, onDone = { confirm() }, tag = "${tag}Password")
                    val shown = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else error
                    shown?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("${tag}Error")) }
                    DisabledReason(spacePasswordReason(), tag = "${tag}Reason", show = password.isEmpty() && passwordTouched)
                }
            },
            confirmButton = {
                TextButton(onClick = { confirm() }, enabled = !busy && password.isNotEmpty() && !throttle.active, modifier = Modifier.testTag("${tag}Confirm")) {
                    Text(if (busy) busyAction else action)
                }
            },
            dismissButton = { TextButton(onClick = { onDone(null) }, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
        )
    }
}

@Composable
internal fun ResetDialog(activity: FragmentActivity, onExport: () -> Unit, onDone: () -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    val stage by app.vault.stage.collectAsStateWithLifecycle()
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val biometric = app.biometric
    val auth = resetAuth(stage == Stage.Unlocked, settings.biometric, biometric.available && biometric.enrolled)
    val useBiometrics = auth == ResetAuth.Biometric
    var unsigned by remember { mutableStateOf(false) }
    val needsPassword = auth == ResetAuth.Password || unsigned
    var others by remember { mutableStateOf<Int?>(null) }
    var password by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val throttle = rememberThrottle()
    fun askPassword() {
        unsigned = true
        passwordTouched = true
    }
    LaunchedEffect(Unit) {
        if (stage == Stage.Unlocked && runCatching { app.vault.needsPasswordOnce() }.getOrDefault(false)) askPassword()
        others = runCatching { app.vault.devices().count { !it.`this` } }.getOrDefault(0)
    }
    val alone = others == 0

    fun confirm() {
        if (busy || others == null || (needsPassword && (password.isEmpty() || throttle.active))) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            if (stage == Stage.Unlocked && !unsigned) {
                runCatching { app.resetUnlocked() }.onSuccess { onDone() }.onFailure {
                    error = describe(context, it)
                    busy = false
                }
                return@launch
            }
            if (useBiometrics && !unsigned) {
                val cipher = try {
                    biometric.decrypter()
                } catch (problem: Exception) {
                    error = describe(context, problem)
                    busy = false
                    null
                }
                if (cipher == null) {
                    if (error == null) error = describe(context, Exception("biometrics unavailable"))
                    busy = false
                    return@launch
                }
                when (val outcome = biometric.authenticate(activity, cipher, context.getString(R.string.backup_reset_title))) {
                    is Biometric.Outcome.Passed -> runCatching { app.resetWithSecret(biometric.open(outcome.cipher)) }
                        .onSuccess { onDone() }
                        .onFailure {
                            if (it is TesseraException.Invalid) askPassword() else error = describe(context, it)
                            busy = false
                        }
                    Biometric.Outcome.Interrupted, Biometric.Outcome.Cancelled, Biometric.Outcome.UsePassword -> busy = false
                }
                return@launch
            }
            runCatching { app.reset(password) }.onSuccess { onDone() }.onFailure {
                if (!throttle.adopt(it)) error = describe(context, it)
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
                    if (needsPassword) {
                        TesseraTextField(password, { password = it; passwordTouched = true }, stringResource(R.string.backup_master_password), secret = true, imeAction = if (throttle.active) ImeAction.None else ImeAction.Done, onDone = { confirm() }, tag = "resetPassword")
                        DisabledReason(stringResource(R.string.reason_master_password), tag = "resetReason", show = password.isEmpty() && passwordTouched)
                    }
                    val shown = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else error
                    shown?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("resetError")) }
                }
            },
            confirmButton = {
                TextButton(onClick = { confirm() }, enabled = !busy && others != null && (!needsPassword || (password.isNotEmpty() && !throttle.active)), modifier = Modifier.testTag("resetConfirm")) {
                    Text(if (busy) stringResource(R.string.backup_resetting) else stringResource(R.string.backup_reset), color = Palette.danger)
                }
            },
            dismissButton = { TextButton(onClick = onDone, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
        )
    }
}
