package dev.panzer.tessera.ui.screens

import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.FieldRow
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.label
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.ItemDetails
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

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
            Text(stringResource(R.string.item_earlier_versions), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        val current = item
        val shown = versions
        Text(
            stringResource(if (current == null || shown == null) R.string.item_loading_history else R.string.item_tap_to_copy),
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
        if (current != null && shown != null) {
            Versions(current, shown, open, onToggle = { open = if (open == it) null else it }, onRestore = { restoring = it }, onMessage = onMessage)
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
private fun Versions(current: ItemDetails, versions: List<Version>, open: Version?, onToggle: (Version) -> Unit, onRestore: (Version) -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val view = LocalView.current
    val kind = current.entry.kind
    val values = current.fields.associateBy { it.name }
    val order = listOf(TITLE) + kindFields.getValue(kind).map { it.name }
    LazyColumn(
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.testTag("versions"),
    ) {
        itemsIndexed(versions, key = { _, version -> "${version.millis}:${version.counter}:${version.device}" }) { index, version ->
            val fields = version.fields.filter { !it.name.startsWith(PASSKEY) }
                .sortedBy { field -> order.indexOf(field.name).let { if (it < 0) order.size else it } }
            val differs = fields.filter { values[it.name]?.value != it.value }.map { it.name }.toSet() +
                current.fields.filter { field -> !field.name.startsWith(PASSKEY) && fields.none { it.name == field.name } }.map { it.name }
            Panel {
                Column {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clickable { onToggle(version) }
                            .padding(horizontal = 18.dp, vertical = 12.dp)
                            .testTag("version:$index"),
                    ) {
                        Text(
                            DateUtils.formatDateTime(context, version.millis.toLong(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_SHOW_TIME),
                            style = MaterialTheme.typography.titleMedium,
                            color = Palette.text,
                        )
                        Text(
                            if (differs.isEmpty()) stringResource(R.string.item_same_as_now) else stringResource(R.string.item_different_from_now, differs.joinToString(", ") { if (it == TITLE) resources.getString(R.string.field_title) else label(context, it, kind) }),
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (differs.isEmpty()) Palette.faint else Palette.warning,
                        )
                    }
                    if (open == version) {
                        fields.forEach { field ->
                            Divider()
                            val name = if (field.name == TITLE) stringResource(R.string.field_title) else label(context, field.name, kind)
                            FieldRow(
                                if (field.name in differs) stringResource(R.string.item_was_this, name) else name,
                                field.value,
                                field.protected,
                                onCopy = {
                                    view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
                                    Clipboard.copy(context, field.value, field.protected)
                                    onMessage(Clipboard.copied(context, name, field.protected))
                                },
                                modifier = Modifier.testTag("versionField:${field.name}"),
                            )
                        }
                        if (differs.isNotEmpty()) {
                            Divider()
                            Text(
                                stringResource(R.string.item_restore_version),
                                style = MaterialTheme.typography.labelLarge,
                                color = Palette.accent,
                                modifier = Modifier
                                    .clickable(role = androidx.compose.ui.semantics.Role.Button) { onRestore(version) }
                                    .padding(start = 18.dp, top = 8.dp, bottom = 8.dp)
                                    .testTag("restoreVersion"),
                            )
                        }
                    }
                }
            }
        }
    }
}
