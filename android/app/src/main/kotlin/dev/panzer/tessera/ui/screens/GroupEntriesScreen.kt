package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.GroupSelection
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.SearchField
import dev.panzer.tessera.ui.rememberSearch
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SelectableRow
import dev.panzer.tessera.ui.splitByGroup
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.Entry

@Composable
fun GroupEntriesScreen(group: String, onBack: () -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val selection = remember(group) { GroupSelection(group) }
    var query by remember { mutableStateOf("") }
    var touched by remember(group) { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    val name = groups.firstOrNull { it.id == group }?.name.orEmpty()
    val found = rememberSearch(vault, entries, query, GroupFilter.All, label = { Tags.label(context, it) }, onError = { onMessage(describe(context, it)) })
    val (inside, outside) = remember(found, group) { splitByGroup(found, group) }
    val moves = selection.moves(entries)
    val added = moves.values.count { it != null }
    val removed = moves.values.count { it == null }
    val saveText = when {
        added > 0 && removed > 0 -> stringResource(R.string.vault_group_save_both, added, removed)
        added > 0 -> stringResource(R.string.vault_group_save_added, added)
        removed > 0 -> stringResource(R.string.vault_group_save_removed, removed)
        else -> stringResource(R.string.settings_save)
    }

    fun save() {
        val changes = selection.moves(entries)
        if (busy || changes.isEmpty()) return
        val restore = entries.filter { it.id in changes }.associate { it.id to it.groupId }
        val adding = changes.values.count { it != null }
        val removing = changes.values.count { it == null }
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.moveAll(changes) }
                .onSuccess {
                    val text = if (adding > 0) resources.getQuantityString(R.plurals.vault_group_moved, adding, adding, name)
                    else resources.getQuantityString(R.plurals.vault_group_sent_general, removing, removing)
                    onUndoable(text) { vault.moveAll(restore) }
                    app.filters.group.value = group
                    onBack()
                }
                .onFailure { onMessage(describe(context, it)) }
            busy = false
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Header(stringResource(R.string.vault_choose_title), onBack)
        SearchField(query, onFocus = {}, onChange = { query = it })
        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth().testTag("chooseEntries"),
            contentPadding = PaddingValues(bottom = 24.dp),
        ) {
            if (inside.isNotEmpty()) {
                item(key = "inside") { SectionLabel(stringResource(R.string.vault_in_group, name), Modifier.padding(horizontal = 20.dp)) }
                items(inside, key = { it.id }) { entry ->
                    ChooseRow(entry, selection.checked(entry), showGroup = false) { selection.toggle(entry); touched = true }
                }
            }
            if (outside.isNotEmpty()) {
                if (inside.isNotEmpty()) item(key = "gap") { Spacer(Modifier.height(12.dp)) }
                item(key = "outside") { SectionLabel(stringResource(R.string.vault_other_entries), Modifier.padding(horizontal = 20.dp)) }
                items(outside, key = { it.id }) { entry ->
                    ChooseRow(entry, selection.checked(entry), showGroup = true) { selection.toggle(entry); touched = true }
                }
            }
            if (inside.isEmpty() && outside.isEmpty()) {
                item(key = "empty") {
                    Empty(if (query.isNotBlank()) stringResource(R.string.vault_no_matches, query.trim()) else stringResource(R.string.vault_empty_title))
                }
            }
        }
        DisabledReason(stringResource(R.string.reason_choose_entries), modifier = Modifier.padding(horizontal = 20.dp), tag = "chooseReason", show = moves.isEmpty() && !busy && touched)
        PrimaryButton(
            text = saveText,
            onClick = { save() },
            enabled = moves.isNotEmpty() && !busy,
            busy = busy,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
            tag = "saveGroupEntries",
        )
    }
}

@Composable
private fun ChooseRow(entry: Entry, checked: Boolean, showGroup: Boolean, onToggle: () -> Unit) {
    SelectableRow(
        title = entry.title.ifBlank { stringResource(R.string.vault_untitled) },
        detail = entry.username ?: entry.urls.firstNotNullOfOrNull { Search.site(it) },
        websites = entry.urls,
        checked = checked,
        onToggle = onToggle,
        tag = "chooseEntry:${entry.title}",
        tags = entry.tags,
        badge = if (showGroup) entry.groupName?.let { name -> { Badge(name, Modifier.widthIn(max = 140.dp)) } } else null,
    )
}
