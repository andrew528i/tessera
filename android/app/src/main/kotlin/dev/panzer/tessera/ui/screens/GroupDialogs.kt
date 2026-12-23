package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.DeletionTarget
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.GroupInfo

@Composable
fun NewGroupDialog(onDismiss: () -> Unit, onMessage: (String) -> Unit, announce: Boolean = true, onCreated: (id: String, name: String) -> Unit = { _, _ -> }) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var touched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    fun save() {
        val chosen = name.trim()
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.createGroup(chosen) }
                .onSuccess {
                    if (announce) onMessage(resources.getString(R.string.settings_group_created, chosen))
                    onDismiss()
                    onCreated(it, chosen)
                }
                .onFailure { onMessage(describe(context, it)) }
            busy = false
        }
    }
    Ungated {
        AlertDialog(
            onDismissRequest = onDismiss,
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.settings_new_group)) },
            text = {
                Column {
                    TesseraTextField(name, { name = it; touched = true }, stringResource(R.string.settings_group_name), capitalize = true, imeAction = ImeAction.Done, onDone = { if (name.isNotBlank() && !busy) save() }, tag = "groupName")
                    DisabledReason(stringResource(R.string.reason_group_name), modifier = Modifier.padding(top = 8.dp), tag = "groupNameReason", show = name.isBlank() && touched)
                }
            },
            confirmButton = {
                TextButton(enabled = name.isNotBlank() && !busy, onClick = { save() }, modifier = Modifier.testTag("saveGroup")) { Text(stringResource(R.string.settings_save)) }
            },
            dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.settings_cancel)) } },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GroupEditor(group: GroupInfo, onDismiss: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var name by remember(group.id) { mutableStateOf(group.name) }
    var touched by remember(group.id) { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    val changed = name.isNotBlank() && name.trim() != group.name
    fun save() {
        val chosen = name.trim()
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.renameGroup(group.id, chosen) }
                .onSuccess {
                    onMessage(resources.getString(R.string.settings_group_renamed, chosen))
                    onDismiss()
                }
                .onFailure { onMessage(describe(context, it)) }
            busy = false
        }
    }
    Ungated {
        ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.veiled(), containerColor = Palette.surface) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Text(stringResource(R.string.settings_rename_group), style = MaterialTheme.typography.titleLarge, color = Palette.text)
                TesseraTextField(
                    value = name,
                    onValueChange = { name = it; touched = true },
                    label = stringResource(R.string.settings_group_name),
                    capitalize = true,
                    imeAction = ImeAction.Done,
                    onDone = { if (changed && !busy) save() },
                    tag = "groupName",
                )
                DisabledReason(
                    stringResource(if (name.isBlank()) R.string.reason_group_name else R.string.reason_group_unchanged),
                    tag = "groupNameReason",
                    show = !changed && touched,
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    PrimaryButton(text = stringResource(R.string.settings_save), onClick = { save() }, enabled = changed && !busy, tag = "saveGroup")
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun GroupDeletion(group: GroupInfo, onDone: () -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val count = group.count.toInt()
    var busy by remember { mutableStateOf(false) }
    var toTrash by remember(group.id) { mutableStateOf(false) }
    var destination by remember(group.id) { mutableStateOf<String?>(null) }
    val others = groups.filter { it.id != group.id }
    fun delete() {
        if (busy) return
        busy = true
        val ids = vault.entries.value.filter { it.groupId == group.id }.map { it.id }
        val target = if (toTrash) DeletionTarget.Trash else DeletionTarget.Move(destination)
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.deleteGroup(group.id, target) }
                .onSuccess { moved ->
                    val text = when {
                        moved == 0 -> resources.getString(R.string.settings_group_deleted_alone, group.name)
                        toTrash -> resources.getQuantityString(R.plurals.settings_group_deleted_trashed, moved, group.name, moved)
                        destination == null -> resources.getQuantityString(R.plurals.settings_group_deleted_moved, moved, group.name, moved, resources.getString(R.string.entry_general))
                        else -> resources.getQuantityString(R.plurals.settings_group_deleted_moved, moved, group.name, moved, others.firstOrNull { it.id == destination }?.name.orEmpty())
                    }
                    onDone()
                    onUndoable(text) { vault.restoreGroup(group.name, ids) }
                }
                .onFailure { onMessage(describe(context, it)) }
            busy = false
        }
    }
    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.settings_delete_group_title, group.name), color = Palette.text) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (count > 0) {
                        Text(pluralStringResource(R.plurals.settings_delete_group_count, count, count), color = Palette.muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("deleteGroupCount"))
                    }
                    if (count > 0) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(
                                Modifier.fillMaxWidth().selectable(selected = !toTrash, role = Role.RadioButton, onClick = { toTrash = false }).testTag("deleteMoveTo"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = !toTrash, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
                                Spacer(Modifier.width(8.dp))
                                Text(stringResource(R.string.settings_delete_move_to), style = MaterialTheme.typography.bodyLarge, color = Palette.text)
                            }
                            if (!toTrash) {
                                FlowRow(
                                    Modifier.fillMaxWidth().padding(start = 36.dp).testTag("deleteTargets"),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Pill(stringResource(R.string.entry_general), destination == null, { destination = null }, tag = "deleteTarget:none")
                                    others.forEach { option ->
                                        Pill(option.name, destination == option.id, { destination = option.id }, tag = "deleteTarget:${option.name}")
                                    }
                                }
                            }
                            Row(
                                Modifier.fillMaxWidth().selectable(selected = toTrash, role = Role.RadioButton, onClick = { toTrash = true }).testTag("deleteToTrash"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = toTrash, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
                                Spacer(Modifier.width(8.dp))
                                Column {
                                    Text(stringResource(R.string.settings_delete_move_to_trash), style = MaterialTheme.typography.bodyLarge, color = Palette.text)
                                    Text(stringResource(R.string.settings_delete_restorable), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                                }
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(enabled = !busy, onClick = { delete() }, modifier = Modifier.testTag("confirmDeleteGroup")) {
                    Text(stringResource(R.string.settings_delete_group_button), color = Palette.danger)
                }
            },
            dismissButton = { TextButton(enabled = !busy, onClick = onDone, modifier = Modifier.testTag("cancelDeleteGroup")) { Text(stringResource(R.string.settings_cancel)) } },
        )
    }
}
