package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.GroupInfo

@Composable
fun NewGroupDialog(onDismiss: () -> Unit, onMessage: (String) -> Unit, onCreated: (String) -> Unit = {}) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    fun save() {
        val chosen = name.trim()
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.createGroup(chosen) }
                .onSuccess {
                    onMessage(resources.getString(R.string.settings_group_created, chosen))
                    onDismiss()
                    onCreated(it)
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
            text = { TesseraTextField(name, { name = it }, stringResource(R.string.settings_group_name), capitalize = true, imeAction = ImeAction.Done, onDone = { if (name.isNotBlank() && !busy) save() }, tag = "groupName") },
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
    var busy by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    if (deleting) {
        GroupDeletion(group, onDone = onDismiss, onMessage = onMessage)
        return
    }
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
                Text(stringResource(R.string.settings_edit_group), style = MaterialTheme.typography.titleLarge, color = Palette.text)
                TesseraTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = stringResource(R.string.settings_group_name),
                    capitalize = true,
                    imeAction = ImeAction.Done,
                    onDone = { if (changed && !busy) save() },
                    tag = "groupName",
                )
                PrimaryButton(text = stringResource(R.string.settings_save), onClick = { save() }, enabled = changed && !busy, tag = "saveGroup")
                OutlinedButton(
                    stringResource(R.string.settings_delete_group_button),
                    onClick = { deleting = true },
                    modifier = Modifier.padding(top = 8.dp),
                    color = Palette.danger,
                    tag = "deleteGroup",
                )
            }
        }
    }
}

@Composable
fun GroupDeletion(group: GroupInfo, onDone: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    val count = group.count.toInt()
    var busy by remember { mutableStateOf(false) }
    suspend fun delete() {
        busy = true
        runCatching { vault.deleteGroup(group.id) }
            .onSuccess { onMessage(resources.getString(if (count == 0) R.string.settings_group_removed else R.string.settings_group_deleted, group.name)) }
            .onFailure { onMessage(describe(context, it)) }
        onDone()
    }
    if (count == 0) {
        LaunchedEffect(group.id) { delete() }
        return
    }
    Ungated {
        AlertDialog(
            onDismissRequest = onDone,
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.settings_delete_group, group.name)) },
            text = { Text(pluralStringResource(R.plurals.settings_delete_group_moves, count, count)) },
            confirmButton = {
                TextButton(enabled = !busy, onClick = { scope.launch(Dispatchers.Main.immediate) { delete() } }, modifier = Modifier.testTag("confirmDeleteGroup")) {
                    Text(stringResource(R.string.settings_delete), color = Palette.danger)
                }
            },
            dismissButton = { TextButton(onClick = onDone) { Text(stringResource(R.string.settings_cancel)) } },
        )
    }
}
