package dev.panzer.tessera.ui.screens

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SearchField
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SelectableRow
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.ui.theme.Palette
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.ActivityInfo
import uniffi.tessera.ExportFormat
import uniffi.tessera.ExportedFile
import uniffi.tessera.ImportFormat
import uniffi.tessera.ConflictChoice
import uniffi.tessera.ImportChoices
import uniffi.tessera.ImportPreview
import uniffi.tessera.ImportRow
import uniffi.tessera.ImportRowStatus
import uniffi.tessera.Placement

enum class ImportSource { Tessera, KeepassXc, OnePassword }

class PickedFile(val uri: Uri, val name: String, val data: ByteArray)

class UnsupportedImport(text: String) : Exception(text)

suspend fun readPickedFile(context: Context, uri: Uri): PickedFile = withContext(Dispatchers.IO) {
    val resolver = context.contentResolver
    val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "file"
    val data = resolver.openInputStream(uri)?.use { it.readBytes() } ?: throw NotABackup(context.getString(R.string.backup_unreadable))
    PickedFile(uri, name, data)
}

private fun sourceMatches(source: ImportSource, format: ImportFormat): Boolean =
    when (source) {
        ImportSource.Tessera -> format == ImportFormat.TESSERA_BACKUP
        ImportSource.KeepassXc -> format in listOf(ImportFormat.KDBX, ImportFormat.KEEPASS_XML, ImportFormat.KEEPASS_CSV, ImportFormat.KEEPASS_HTML, ImportFormat.PASSKEY)
        ImportSource.OnePassword -> format in listOf(ImportFormat.ONE_PUX, ImportFormat.ONE_PASSWORD_CSV, ImportFormat.ONE_PIF)
    }

private enum class ImportStep { Source, Pick, Credentials, Preview, Placement, Summary }

fun previewSummary(context: Context, preview: ImportPreview): List<String> = listOfNotNull(
    preview.logins.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_logins, it.toInt(), it.toInt()) },
    preview.notes.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_notes, it.toInt(), it.toInt()) },
    preview.cards.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_cards, it.toInt(), it.toInt()) },
    preview.ssh.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_ssh, it.toInt(), it.toInt()) },
    preview.passkeys.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_passkeys, it.toInt(), it.toInt()) },
)

fun skipReason(context: Context, reason: String): String = when (reason) {
    "recycle-bin" -> context.getString(R.string.import_skipped_recycle)
    "passkey" -> context.getString(R.string.import_skipped_passkey)
    else -> reason
}

fun warningText(context: Context, kind: String): String = when (kind) {
    "expired" -> context.getString(R.string.import_warning_expired)
    "totp" -> context.getString(R.string.import_warning_totp)
    "lost-tags" -> context.getString(R.string.import_warning_tags)
    "lost-history" -> context.getString(R.string.import_warning_history)
    "lost-attachments" -> context.getString(R.string.import_warning_attachments)
    "lost-icons" -> context.getString(R.string.import_warning_icons)
    else -> kind
}

fun importResultSummary(context: Context, result: uniffi.tessera.FileImportResult): String {
    val parts = listOfNotNull(
        result.added.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_added, it.toInt(), it.toInt()) },
        result.replaced.takeIf { it > 0u }?.let { context.getString(R.string.import_replaced, it.toInt()) },
        result.copied.takeIf { it > 0u }?.let { context.getString(R.string.import_copied, it.toInt()) },
        result.updated.takeIf { it > 0u }?.let { context.getString(R.string.import_updated, it.toInt()) },
        result.skippedUser.takeIf { it > 0u }?.let { context.getString(R.string.import_skipped_user, it.toInt()) },
        result.skippedCopies.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_duplicates, it.toInt(), it.toInt()) },
        result.skippedRecycle.takeIf { it > 0u }?.let { context.getString(R.string.import_recycle_left, it.toInt()) },
        result.skipped.size.takeIf { it > 0 }?.let { context.getString(R.string.import_skipped, it) },
    )
    return if (parts.isEmpty()) context.getString(R.string.import_nothing) else parts.joinToString(", ").replaceFirstChar { it.uppercase() }
}

@Composable
fun ImportFlowScreen(
    initialSource: ImportSource? = null,
    onBack: () -> Unit,
    onDone: (groupId: String?) -> Unit,
    onHealth: () -> Unit = {},
    onMessage: (String) -> Unit = {},
) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var source by remember { mutableStateOf(initialSource) }
    var step by remember { mutableStateOf(if (initialSource == null) ImportStep.Source else ImportStep.Pick) }
    var file by remember { mutableStateOf<PickedFile?>(null) }
    var format by remember { mutableStateOf<ImportFormat?>(null) }
    var password by remember { mutableStateOf("") }
    var keyFile by remember { mutableStateOf<ByteArray?>(null) }
    var keyFileName by remember { mutableStateOf<String?>(null) }
    var preview by remember { mutableStateOf<ImportPreview?>(null) }
    var selectedKeys by remember { mutableStateOf<Set<String>>(emptySet()) }
    var conflictChoices by remember { mutableStateOf<Map<String, ConflictChoice>>(emptyMap()) }
    var defaultConflict by remember { mutableStateOf(ConflictChoice.KEEP_BOTH) }
    var query by remember { mutableStateOf("") }
    var placementGroup by remember { mutableStateOf("KeePassXC") }
    var placeGroup by remember { mutableStateOf(true) }
    var placeFolders by remember { mutableStateOf(false) }
    var placeNone by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<uniffi.tessera.FileImportResult?>(null) }
    var openGroupId by remember { mutableStateOf<String?>(null) }
    var offerHealth by remember { mutableStateOf(false) }
    var deleteCandidate by remember { mutableStateOf<PickedFile?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    DisposableEffect(Unit) {
        onDispose {
            file?.data?.fill(0)
            keyFile?.fill(0)
        }
    }

    fun applyPreview(data: ImportPreview) {
        preview = data
        selectedKeys = data.rows.filter { it.checkedByDefault }.map { it.key }.toSet()
        conflictChoices = emptyMap()
        defaultConflict = ConflictChoice.KEEP_BOTH
        query = ""
        step = ImportStep.Preview
    }

    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val picked = readPickedFile(context, uri)
                val chosenSource = source
                if (chosenSource == null) throw UnsupportedImport(context.getString(R.string.import_unsupported, picked.name))
                val detected = app.vault.detectFormat(picked.name, picked.data)
                    ?: throw UnsupportedImport(context.getString(R.string.import_unsupported, picked.name))
                if (!sourceMatches(chosenSource, detected)) {
                    val message = when (chosenSource) {
                        ImportSource.Tessera -> R.string.import_wrong_source_tessera
                        ImportSource.KeepassXc -> R.string.import_wrong_source_keepassxc
                        ImportSource.OnePassword -> R.string.import_wrong_source_onepassword
                    }
                    throw UnsupportedImport(context.getString(message))
                }
                file?.data?.fill(0)
                file = picked
                format = detected
                password = ""
                keyFile?.fill(0)
                keyFile = null
                keyFileName = null
                preview = null
                if (app.vault.needsPassword(detected)) {
                    step = ImportStep.Credentials
                } else {
                    busy = true
                    try {
                        val data = app.vault.previewImport(detected, picked.data, null, null)
                        applyPreview(data)
                    } finally {
                        busy = false
                    }
                }
            }.onFailure { error = describe(context, it) }
        }
    }
    val pickKeyFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val key = readPickedFile(context, uri)
                keyFile?.fill(0)
                keyFile = key.data
                keyFileName = key.name
            }.onFailure { error = describe(context, it) }
        }
    }

    fun back() {
        error = null
        when (step) {
            ImportStep.Source -> onBack()
            ImportStep.Pick -> if (initialSource == null) step = ImportStep.Source else onBack()
            ImportStep.Credentials -> step = ImportStep.Pick
            ImportStep.Preview -> step = if (format?.let { app.vault.needsPassword(it) } == true) ImportStep.Credentials else ImportStep.Pick
            ImportStep.Placement -> step = ImportStep.Preview
            ImportStep.Summary -> onBack()
        }
    }

    BackHandler { back() }

    fun continueCredentials() {
        val chosen = format ?: return
        val picked = file ?: return
        val needed = app.vault.needsPassword(chosen)
        if (needed && chosen == ImportFormat.TESSERA_BACKUP && password.isEmpty()) {
            error = resources.getString(R.string.import_password_needed)
            return
        }
        if (needed && chosen == ImportFormat.KDBX && password.isEmpty() && keyFile == null) {
            error = resources.getString(R.string.import_password_or_key_file)
            return
        }
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val data = app.vault.previewImport(chosen, picked.data, password.ifEmpty { null }, keyFile)
                applyPreview(data)
            }.onFailure { error = describe(context, it) }
            busy = false
        }
    }

    fun preparePlacement() {
        when (source) {
            ImportSource.KeepassXc -> {
                placeGroup = true
                placeFolders = false
                placeNone = false
                placementGroup = "KeePassXC"
            }
            ImportSource.OnePassword -> {
                placeGroup = true
                placeFolders = false
                placeNone = false
                placementGroup = "1Password"
            }
            else -> {
                placeGroup = false
                placeFolders = true
                placeNone = false
            }
        }
        step = ImportStep.Placement
    }

    fun runImport() {
        val chosen = format ?: return
        val picked = file ?: return
        val rows = preview?.rows ?: emptyList()
        val keys = rows.map { it.key }.filter { selectedKeys.contains(it) }
        val choices = ImportChoices(keys = keys, conflicts = conflictChoices, defaultConflict = defaultConflict)
        val groupName = placementGroup.trim().ifEmpty { if (source == ImportSource.OnePassword) "1Password" else "KeePassXC" }
        val placement = if (placeGroup) Placement.GROUP else if (placeNone) Placement.GENERAL else Placement.KEEP_FOLDERS
        busy = true
        error = null
        val before = app.vault.groups.value.map { it.name }.toSet()
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val report = app.vault.importFile(chosen, picked.data, password.ifEmpty { null }, keyFile, placement, groupName, choices)
                result = report
                password = ""
                keyFile?.fill(0)
                keyFile = null
                preview = null
                step = ImportStep.Summary
                if (!app.vault.needsPassword(chosen)) deleteCandidate = picked
                val groups = app.vault.groups.value
                openGroupId = when {
                    placeGroup -> groups.firstOrNull { it.name == groupName }?.id
                    placeNone -> "none"
                    placeFolders -> groups.firstOrNull { it.name !in before }?.id
                    else -> null
                }
                if (report.added > 0u || report.copied > 0u || report.replaced > 0u) {
                    val health = runCatching { app.vault.health() }.getOrNull()
                    offerHealth = health != null && (health.weak.isNotEmpty() || health.reused.isNotEmpty())
                }
            }.onFailure { error = describe(context, it) }
            busy = false
        }
    }

    Column(
        Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .testTag("importFlow"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.padding(horizontal = 20.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.import_back), { back() }, tag = "importBack")
            Text(stringResource(R.string.import_title), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        if (step == ImportStep.Preview) {
            val data = preview
            if (data != null) {
                ReviewList(
                    preview = data,
                    query = query,
                    onQuery = { query = it },
                    selectedKeys = selectedKeys,
                    onSelected = { selectedKeys = it },
                    conflictChoices = conflictChoices,
                    onConflicts = { conflictChoices = it },
                    defaultConflict = defaultConflict,
                    onDefault = { defaultConflict = it },
                    onNext = { preparePlacement() },
                    modifier = Modifier.weight(1f),
                )
            } else {
                Spacer(Modifier.weight(1f))
            }
        } else {
            Column(
                Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                when (step) {
                    ImportStep.Source -> {
                        Text(stringResource(R.string.import_source_title), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                        Panel {
                            Column {
                                SettingRow(stringResource(R.string.import_source_tessera), stringResource(R.string.import_source_tessera_subtitle), onClick = {
                                    source = ImportSource.Tessera
                                    step = ImportStep.Pick
                                }, tag = "sourceTessera")
                                Divider()
                                SettingRow(stringResource(R.string.import_source_keepassxc), stringResource(R.string.import_source_keepassxc_subtitle), onClick = {
                                    source = ImportSource.KeepassXc
                                    step = ImportStep.Pick
                                }, tag = "sourceKeepassxc")
                                Divider()
                                SettingRow(stringResource(R.string.import_source_onepassword), stringResource(R.string.import_source_onepassword_subtitle), onClick = {
                                    source = ImportSource.OnePassword
                                    step = ImportStep.Pick
                                }, tag = "sourceOnepassword")
                            }
                        }
                    }
                    ImportStep.Pick -> {
                        val chosenSource = source
                        Text(
                            when (chosenSource) {
                                ImportSource.Tessera -> stringResource(R.string.import_pick_tessera)
                                ImportSource.KeepassXc -> stringResource(R.string.import_pick_keepassxc)
                                ImportSource.OnePassword -> stringResource(R.string.import_pick_onepassword)
                                null -> stringResource(R.string.import_pick_tessera)
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.muted,
                        )
                        val chosen = file
                        if (chosen != null && format != null) {
                            Text(chosen.name, style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag("pickedFile"))
                        }
                        PrimaryButton(
                            text = stringResource(if (chosen == null) R.string.import_choose_button else R.string.import_choose_another),
                            onClick = {
                                app.expectingReturn = true
                                pickFile.launch(arrayOf("*/*"))
                            },
                            busy = busy,
                            tag = "importChooseFile",
                        )
                        if (chosen != null && format != null && !app.vault.needsPassword(format!!)) {
                            PrimaryButton(stringResource(R.string.import_continue), onClick = { continueCredentials() }, modifier = Modifier.testTag("importUnencryptedContinue"), tag = "")
                        }
                    }
                    ImportStep.Credentials -> {
                        val chosen = format
                        val picked = file
                        Text(picked?.name.orEmpty(), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                        TesseraTextField(password, { password = it }, stringResource(R.string.import_password_label), secret = true, tag = "importPassword")
                        if (chosen == ImportFormat.KDBX) {
                            val keyName = keyFileName
                            Text(
                                if (keyName == null) stringResource(R.string.import_key_file_none) else stringResource(R.string.import_key_file_chosen, keyName),
                                style = MaterialTheme.typography.bodyMedium,
                                color = Palette.muted,
                                modifier = Modifier.testTag("keyFileChosen"),
                            )
                            QuietButton(stringResource(R.string.import_key_file), onClick = {
                                app.expectingReturn = true
                                pickKeyFile.launch(arrayOf("*/*"))
                            }, tag = "importChooseKeyFile")
                        }
                        PrimaryButton(stringResource(if (busy) R.string.import_loading else R.string.import_continue), onClick = { continueCredentials() }, busy = busy, tag = "importContinue")
                    }
                    ImportStep.Placement -> {
                        Text(stringResource(R.string.import_placement_title), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                        Panel {
                            Column {
                                PlacementRow(stringResource(R.string.import_place_folders), placeFolders, "placeFolders") { placeFolders = true; placeGroup = false; placeNone = false }
                                Divider()
                                PlacementRow(stringResource(R.string.import_place_group), placeGroup, "placeGroup") { placeGroup = true; placeFolders = false; placeNone = false }
                                if (placeGroup) {
                                    TesseraTextField(placementGroup, { placementGroup = it }, stringResource(R.string.import_place_group_name), tag = "importGroupName")
                                }
                                Divider()
                                PlacementRow(stringResource(R.string.import_place_none), placeNone, "placeNoGroup") { placeNone = true; placeGroup = false; placeFolders = false }
                            }
                        }
                        PrimaryButton(stringResource(if (busy) R.string.import_importing else R.string.import_confirm), onClick = { runImport() }, busy = busy, tag = "importConfirm")
                    }
                    ImportStep.Summary -> {
                        val report = result
                        if (report != null) {
                            Text(stringResource(R.string.import_summary_title), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                            Panel {
                                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Text(importResultSummary(context, report), style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.testTag("importSummary"))
                                    if (report.skipped.isNotEmpty()) {
                                        report.skipped.forEach { skipped ->
                                            Text("${skipped.title}: ${skipReason(context, skipped.reason)}", style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                                        }
                                    }
                                }
                            }
                            if ((report.added > 0u || report.copied > 0u) && openGroupId != null) {
                                PrimaryButton(stringResource(R.string.import_open_group), onClick = { onDone(openGroupId) }, tag = "openGroup")
                            }
                            if (offerHealth) {
                                QuietButton(stringResource(R.string.import_open_health), onClick = onHealth, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "openHealth")
                            }
                            PrimaryButton(stringResource(R.string.import_done), onClick = { onDone(null) }, tag = "importDone")
                        }
                    }
                    ImportStep.Preview -> {}
                }
            }
        }
        error?.let {
            Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(horizontal = 20.dp).testTag("importError"))
        }
    }

    deleteCandidate?.let { picked ->
        Ungated {
            AlertDialog(
                onDismissRequest = { deleteCandidate = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.import_delete_title)) },
                text = { Text(stringResource(R.string.import_delete_text, picked.name), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        runCatching { DocumentsContract.deleteDocument(context.contentResolver, picked.uri) }
                        scope.launch(Dispatchers.Main.immediate) { onMessage(resources.getString(R.string.import_deleted, picked.name)) }
                        deleteCandidate = null
                    }, modifier = Modifier.testTag("importDeleteYes")) { Text(stringResource(R.string.import_delete_yes), color = Palette.danger) }
                },
                dismissButton = {
                    TextButton(onClick = { deleteCandidate = null }, modifier = Modifier.testTag("importDeleteNo")) { Text(stringResource(R.string.import_delete_no)) }
                },
            )
        }
    }
}

private data class ReviewSection(val id: String, val title: Int, val rows: List<ImportRow>)

@Composable
private fun ReviewList(
    preview: ImportPreview,
    query: String,
    onQuery: (String) -> Unit,
    selectedKeys: Set<String>,
    onSelected: (Set<String>) -> Unit,
    conflictChoices: Map<String, ConflictChoice>,
    onConflicts: (Map<String, ConflictChoice>) -> Unit,
    defaultConflict: ConflictChoice,
    onDefault: (ConflictChoice) -> Unit,
    onNext: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    var expanded by remember { mutableStateOf<Map<String, Boolean>>(emptyMap()) }
    val filtered = remember(preview.rows, query) {
        val text = query.trim()
        if (text.isEmpty()) preview.rows
        else preview.rows.filter { row -> row.title.contains(text, ignoreCase = true) || row.username.contains(text, ignoreCase = true) || row.host.contains(text, ignoreCase = true) }
    }
    val sections = remember(filtered) {
        listOf(
            ReviewSection("conflicts", R.string.import_section_conflicts, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.CONFLICT }),
            ReviewSection("updates", R.string.import_section_updates, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.UPDATE }),
            ReviewSection("new", R.string.import_section_new, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.NEW }),
            ReviewSection("copies", R.string.import_section_copies, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.COPY }),
            ReviewSection("recycle", R.string.import_section_recycle, filtered.filter { it.inRecycleBin }),
        ).filter { it.rows.isNotEmpty() }
    }
    val conflictRows = preview.rows.filter { !it.inRecycleBin && it.status == ImportRowStatus.CONFLICT }
    fun choiceFor(row: ImportRow): ConflictChoice = conflictChoices[row.key] ?: defaultConflict
    val importable = preview.rows.count { row ->
        if (!selectedKeys.contains(row.key)) return@count false
        if (row.status == ImportRowStatus.CONFLICT && !row.inRecycleBin && choiceFor(row) == ConflictChoice.SKIP) return@count false
        true
    }
    val conflicts = preview.rows.count { it.status == ImportRowStatus.CONFLICT && !it.inRecycleBin }
    val copies = preview.rows.count { it.status == ImportRowStatus.COPY && !it.inRecycleBin }
    val header = listOfNotNull(
        context.resources.getQuantityString(R.plurals.import_review_entries, preview.rows.size, preview.rows.size),
        conflicts.takeIf { it > 0 }?.let { context.resources.getQuantityString(R.plurals.import_review_conflicts, it, it) },
        copies.takeIf { it > 0 }?.let { context.resources.getQuantityString(R.plurals.import_review_already, it, it) },
    ).joinToString(" · ")
    Column(modifier) {
        Text(
            header,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            modifier = Modifier.padding(horizontal = 20.dp).testTag("importReviewSummary"),
        )
        SearchField(query, onFocus = {}, onChange = onQuery)
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 8.dp)) {
            sections.forEach { section ->
                val open = query.isNotBlank() || expanded[section.id] ?: (section.id != "copies" && section.id != "recycle")
                val keys = section.rows.map { it.key }
                val allSelected = keys.isNotEmpty() && keys.all { selectedKeys.contains(it) }
                item(key = "header:${section.id}") {
                    Column(Modifier.fillMaxWidth().padding(top = 6.dp)) {
                        Row(
                            Modifier.fillMaxWidth().padding(horizontal = 20.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Row(
                                Modifier.weight(1f).clickable(role = Role.Button) {
                                    expanded = expanded + (section.id to !open)
                                }.testTag("sectionToggle:${section.id}"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                SectionLabel(stringResource(section.title) + " · ${section.rows.size}")
                                Spacer(Modifier.width(6.dp))
                                Text(if (open) "▾" else "▸", color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                            }
                            Text(
                                stringResource(if (allSelected) R.string.import_select_none else R.string.import_select_all),
                                style = MaterialTheme.typography.labelLarge,
                                color = Palette.accent,
                                modifier = Modifier.clickable(role = Role.Button) {
                                    val next = selectedKeys.toMutableSet()
                                    if (allSelected) next.removeAll(keys.toSet())
                                    else next.addAll(keys)
                                    onSelected(next)
                                }.padding(6.dp).testTag("sectionSelect:${section.id}"),
                            )
                        }
                        if (section.id == "conflicts" && open) {
                            Row(
                                Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(stringResource(R.string.import_apply_all), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                Pill(stringResource(R.string.import_choice_keep_both), defaultConflict == ConflictChoice.KEEP_BOTH, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.KEEP_BOTH)
                                }, tag = "applyAll:keepBoth")
                                Pill(stringResource(R.string.import_choice_replace), defaultConflict == ConflictChoice.REPLACE, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.REPLACE)
                                }, tag = "applyAll:replace")
                                Pill(stringResource(R.string.import_choice_skip), defaultConflict == ConflictChoice.SKIP, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.SKIP)
                                }, tag = "applyAll:skip")
                            }
                        }
                    }
                }
                if (open) {
                    items(section.rows, key = { "row:${it.key}" }) { row ->
                        val conflict = row.status == ImportRowStatus.CONFLICT && !row.inRecycleBin
                        ReviewRow(
                            row = row,
                            checked = selectedKeys.contains(row.key),
                            onToggle = {
                                val next = selectedKeys.toMutableSet()
                                if (!next.add(row.key)) next.remove(row.key)
                                onSelected(next)
                            },
                            conflictChoice = if (conflict) choiceFor(row) else null,
                            onChoice = { choice -> onConflicts(conflictChoices + (row.key to choice)) },
                        )
                    }
                }
            }
        }
        Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
            PrimaryButton(
                text = pluralStringResource(R.plurals.import_button, importable, importable),
                onClick = onNext,
                enabled = importable > 0,
                tag = "importNext",
            )
        }
    }
}

@Composable
private fun ReviewRow(
    row: ImportRow,
    checked: Boolean,
    onToggle: () -> Unit,
    conflictChoice: ConflictChoice?,
    onChoice: (ConflictChoice) -> Unit,
) {
    val context = LocalContext.current
    val warnings = warningList(context, row)
    val detail = listOfNotNull(row.username.takeIf { it.isNotEmpty() }, row.host.takeIf { it.isNotEmpty() }).distinct().joinToString(" · ").ifEmpty { null }
    SelectableRow(
        title = row.title.ifBlank { stringResource(R.string.vault_untitled) },
        detail = detail,
        websites = listOfNotNull(row.host.takeIf { it.isNotEmpty() }),
        checked = checked,
        onToggle = onToggle,
        tag = "importRow:${row.key}",
        badge = row.group?.takeIf { it.isNotBlank() }?.let { group -> { Badge(group, Modifier.widthIn(max = 140.dp)) } },
        note = if (warnings.isNotEmpty()) {
            {
                Text(
                    warnings.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        } else {
            null
        },
        footer = if (conflictChoice != null) {
            {
                val existing = row.existingTitle.orEmpty()
                val group = row.existingGroup.orEmpty().takeIf { it.isNotBlank() }?.let { " " + stringResource(R.string.import_conflict_group, it) }.orEmpty()
                Text(
                    stringResource(R.string.import_conflict_with, existing, group),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.padding(start = 56.dp),
                )
                if (row.changedFields.isNotEmpty()) {
                    Text(
                        stringResource(R.string.import_changed_fields, row.changedFields.joinToString(", ")),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                        modifier = Modifier.padding(start = 56.dp),
                    )
                }
                Row(
                    Modifier.padding(start = 56.dp, top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Pill(stringResource(R.string.import_choice_keep_both), conflictChoice == ConflictChoice.KEEP_BOTH, { onChoice(ConflictChoice.KEEP_BOTH) }, tag = "conflictChoice:${row.key}:keepBoth")
                    Pill(stringResource(R.string.import_choice_replace), conflictChoice == ConflictChoice.REPLACE, { onChoice(ConflictChoice.REPLACE) }, tag = "conflictChoice:${row.key}:replace")
                    Pill(stringResource(R.string.import_choice_skip), conflictChoice == ConflictChoice.SKIP, { onChoice(ConflictChoice.SKIP) }, tag = "conflictChoice:${row.key}:skip")
                }
            }
        } else {
            null
        },
    )
}

private fun warningList(context: Context, row: ImportRow): List<String> {
    val kinds = row.warnings.map { it.kind }.distinct().toMutableList()
    if (row.expired && !kinds.contains("expired")) kinds.add(0, "expired")
    return kinds.map { warningText(context, it) }
}

@Composable
private fun PlacementRow(label: String, selected: Boolean, tag: String, onPick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .selectable(selected = selected, role = Role.RadioButton, onClick = onPick)
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
        Spacer(Modifier.width(10.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = Palette.text)
    }
}

@Composable
fun BringPasswordsScreen(activity: androidx.fragment.app.FragmentActivity, onFinish: () -> Unit) {
    var source by remember { mutableStateOf<ImportSource?>(null) }
    val app = TesseraApplication.of(activity)
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)

    fun finish(groupId: String? = null) {
        scope.launch(Dispatchers.Main.immediate) {
            if (groupId != null) app.filters.group.value = groupId
            keepFingerprint(activity, settings)
            app.vault.enter()
            onFinish()
        }
    }

    val chosen = source
    if (chosen == null) {
        Column(
            Modifier
                .fillMaxSize()
                .safeDrawingPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 32.dp)
                .testTag("bring"),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Brand(stringResource(R.string.bring_title))
            Text(stringResource(R.string.bring_text), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            Panel {
                Column {
                    SettingRow(stringResource(R.string.import_source_tessera), stringResource(R.string.import_source_tessera_subtitle), onClick = { source = ImportSource.Tessera }, tag = "bringTessera")
                    Divider()
                    SettingRow(stringResource(R.string.import_source_keepassxc), stringResource(R.string.import_source_keepassxc_subtitle), onClick = { source = ImportSource.KeepassXc }, tag = "bringKeepassxc")
                    Divider()
                    SettingRow(stringResource(R.string.import_source_onepassword), stringResource(R.string.import_source_onepassword_subtitle), onClick = { source = ImportSource.OnePassword }, tag = "bringOnepassword")
                }
            }
            QuietButton(stringResource(R.string.import_source_skip), onClick = { finish() }, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "bringSkip")
        }
    } else {
        ImportFlowScreen(
            initialSource = chosen,
            onBack = { source = null },
            onDone = { groupId -> finish(groupId) },
            onHealth = {},
            onMessage = {},
        )
    }
}

@Composable
fun ActivityScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var items by remember { mutableStateOf<List<ActivityInfo>>(emptyList()) }
    var revision by remember { mutableIntStateOf(0) }
    var undoing by remember { mutableStateOf<ActivityInfo?>(null) }
    var preview by remember { mutableStateOf<uniffi.tessera.UndoPreview?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(revision) {
        runCatching { app.vault.activity() }.onSuccess { items = it }.onFailure { error = describe(context, it) }
    }
    LaunchedEffect(undoing) {
        val target = undoing ?: return@LaunchedEffect
        preview = null
        runCatching { app.vault.undoPreview(target.id) }.onSuccess { preview = it }.onFailure {
            error = describe(context, it)
            undoing = null
        }
    }

    Column(
        Modifier
            .fillMaxSize()
            .background(Palette.background)
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 16.dp)
            .testTag("activity"),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Header(stringResource(R.string.activity_title), onBack)
        if (items.isEmpty()) {
            Text(stringResource(R.string.activity_empty), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
        }
        items.forEach { activity ->
            Panel(Modifier.testTag("activity:${activity.id}")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    val when_ = DateUtils.formatDateTime(context, activity.time.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME)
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
                            QuietButton(stringResource(R.string.activity_undo), onClick = { undoing = activity }, tag = "undo:${activity.id}")
                        }
                    }
                }
            }
        }
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium) }
    }

    undoing?.let { target ->
        val shown = preview
        Ungated {
            AlertDialog(
                onDismissRequest = { if (!busy) undoing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.activity_undo_title)) },
                text = {
                    val text = if (shown == null || shown.undone) {
                        stringResource(R.string.activity_undo_wait)
                    } else {
                        val base = stringResource(R.string.activity_undo_text, shown.entries.toInt(), shown.edited.toInt())
                        val restored = if (shown.restored > 0u) "\n" + stringResource(R.string.activity_undo_restored, shown.restored.toInt()) else ""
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
                            if (shown != null && shown.undone) {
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
fun ExportDialog(
    format: ExportFormat,
    onDismiss: () -> Unit,
    onSave: (ExportedFile) -> Unit,
    onMessage: (String) -> Unit,
) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var pending by remember { mutableStateOf<ExportedFile?>(null) }

    val signIn = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val exported = pending
        pending = null
        if (uri == null || exported == null) {
            exported?.data?.fill(0)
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
            onDismiss()
        }
    }

    fun unlock() {
        if (busy || password.isEmpty()) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.exportFile(format, password) }
                .onSuccess { exported ->
                    password = ""
                    if (exported.lost.isEmpty()) {
                        onSave(exported)
                    } else {
                        pending = exported
                    }
                }
                .onFailure { error = describe(context, it) }
            busy = false
        }
    }

    if (pending == null) {
        Ungated {
            AlertDialog(
                onDismissRequest = { if (!busy) onDismiss() },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.backup_export_title)) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(stringResource(R.string.backup_export_text), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                        TesseraTextField(password, { password = it }, stringResource(R.string.backup_master_password), secret = true, tag = "exportPassword")
                        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("exportError")) }
                    }
                },
                confirmButton = {
                    TextButton(onClick = { unlock() }, enabled = !busy && password.isNotEmpty(), modifier = Modifier.testTag("exportConfirm")) {
                        Text(if (busy) stringResource(R.string.backup_encrypting) else stringResource(R.string.backup_export))
                    }
                },
                dismissButton = { TextButton(onClick = onDismiss, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
            )
        }
    }

    val exported = pending
    if (exported != null) {
        Ungated {
            AlertDialog(
                onDismissRequest = { exported.data.fill(0); pending = null; onDismiss() },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.export_losses_title)) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        exported.lost.forEach { loss ->
                            val text = when (loss.kind) {
                                "attachments" -> context.resources.getQuantityString(R.plurals.export_loss_attachments, loss.count.toInt(), loss.count.toInt())
                                "history" -> context.resources.getQuantityString(R.plurals.export_loss_history, loss.count.toInt(), loss.count.toInt())
                                else -> "${loss.count} ${loss.kind}"
                            }
                            Text(text, color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                },
                confirmButton = {
                    TextButton(onClick = {
                        val name = if (format == ExportFormat.TESSERA_BACKUP) "tessera-${java.time.LocalDate.now()}.tessera" else "tessera-${java.time.LocalDate.now()}.xml"
                        app.expectingReturn = true
                        signIn.launch(name)
                    }, modifier = Modifier.testTag("exportLossOk")) { Text(stringResource(R.string.export_loss_continue)) }
                },
                dismissButton = {
                    TextButton(onClick = { exported.data.fill(0); pending = null; onDismiss() }, modifier = Modifier.testTag("exportLossCancel")) {
                        Text(stringResource(R.string.backup_cancel))
                    }
                },
            )
        }
    }
}
