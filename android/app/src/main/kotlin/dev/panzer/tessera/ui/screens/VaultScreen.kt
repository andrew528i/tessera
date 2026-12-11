package dev.panzer.tessera.ui.screens

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.StickyNote2
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.SyncState
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.Entry
import uniffi.tessera.Kind

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VaultScreen(onOpen: (String) -> Unit, onCreate: (Kind) -> Unit, onSettings: () -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val groups by vault.groups.collectAsStateWithLifecycle()
    val sync by vault.sync.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var query by rememberSaveable { mutableStateOf("") }
    var filterKey by rememberSaveable { mutableStateOf("all") }
    var choosing by remember { mutableStateOf(false) }
    val filter = when (filterKey) {
        "all" -> GroupFilter.All
        "none" -> GroupFilter.Ungrouped
        else -> GroupFilter.Group(filterKey)
    }
    val shown = Search.filter(entries, query, filter)

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            Column(Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Tessera", style = MaterialTheme.typography.displaySmall, color = Palette.text)
                        SyncLine(sync)
                    }
                    IconAction(Icons.Rounded.Lock, "Lock", onClick = { vault.lock() }, tint = Palette.muted, tag = "lock")
                    IconAction(Icons.Rounded.Settings, "Settings", onClick = onSettings, tint = Palette.muted, tag = "settings")
                }
            }
            SearchField(query) { query = it }
            LazyRow(
                contentPadding = PaddingValues(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(bottom = 10.dp),
            ) {
                item { Pill("All", filterKey == "all", { filterKey = "all" }, tag = "group:all") }
                if (groups.isNotEmpty()) {
                    item { Pill("General  ${entries.count { it.groupId == null }}", filterKey == "none", { filterKey = "none" }, tag = "group:none") }
                }
                items(groups, key = { it.id }) { group ->
                    Pill("${group.name}  ${group.count}", filterKey == group.id, { filterKey = group.id }, tag = "group:${group.name}")
                }
            }
            PullToRefreshBox(
                isRefreshing = sync.running,
                onRefresh = { scope.launch(Dispatchers.Main.immediate) { runCatching { vault.syncNow() } } },
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) {
                LazyColumn(
                    modifier = Modifier.fillMaxSize().testTag("entries"),
                    contentPadding = PaddingValues(bottom = 120.dp),
                ) {
                    if (shown.isEmpty()) {
                        item { Empty(if (entries.isEmpty()) "Nothing here yet. Tap + to add your first password." else "Nothing matches") }
                    }
                    items(shown, key = { it.id }) { entry -> EntryRow(entry) { onOpen(entry.id) } }
                }
            }
        }
        Box(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .navigationBarsPadding()
                .padding(24.dp)
                .size(62.dp)
                .clip(CircleShape)
                .background(Palette.accent)
                .clickable { choosing = true }
                .testTag("add"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Add, contentDescription = "Add", tint = Color.White, modifier = Modifier.size(30.dp))
        }
    }

    if (choosing) {
        ModalBottomSheet(onDismissRequest = { choosing = false }, containerColor = Palette.surface) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp)) {
                Text("New", style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.padding(bottom = 12.dp))
                listOf(
                    Kind.LOGIN to Icons.Rounded.Key,
                    Kind.NOTE to Icons.Rounded.StickyNote2,
                    Kind.CARD to Icons.Rounded.CreditCard,
                    Kind.SSH to Icons.Rounded.Terminal,
                ).forEach { (kind, icon) ->
                    KindRow(kindNames.getValue(kind), icon) {
                        choosing = false
                        onCreate(kind)
                    }
                }
            }
        }
    }
}

@Composable
private fun SyncLine(sync: SyncState) {
    val text = when {
        sync.running -> "Syncing…"
        sync.error != null -> "Offline · syncs at home"
        sync.last > 0 && System.currentTimeMillis() - sync.last < DateUtils.MINUTE_IN_MILLIS -> "Synced just now"
        sync.last > 0 -> "Synced " + DateUtils.getRelativeTimeSpanString(sync.last, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)
        else -> "Not synced yet"
    }
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = if (sync.error != null && !sync.running) Palette.warning else Palette.muted,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(top = 2.dp, bottom = 14.dp).testTag("syncStatus"),
    )
}

@Composable
private fun SearchField(query: String, onChange: (String) -> Unit) {
    Row(
        modifier = Modifier
            .padding(horizontal = 20.dp, vertical = 4.dp)
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .background(Palette.raised)
            .border(1.dp, Palette.outline, MaterialTheme.shapes.small)
            .padding(horizontal = 14.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = Palette.faint, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(10.dp))
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text("Search", color = Palette.faint, fontSize = 17.sp)
            BasicTextField(
                value = query,
                onValueChange = onChange,
                singleLine = true,
                textStyle = TextStyle(color = Palette.text, fontSize = 17.sp),
                cursorBrush = SolidColor(Palette.accent),
                modifier = Modifier.fillMaxWidth().testTag("search"),
            )
        }
    }
    Spacer(Modifier.height(12.dp))
}

@Composable
private fun EntryRow(entry: Entry, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 10.dp)
            .testTag("entry:${entry.title}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(entry.title, website = entry.urls.firstOrNull())
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(entry.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.titleMedium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val detail = listOfNotNull(
                entry.username,
                if (entry.kind != Kind.LOGIN) kindNames[entry.kind] else null,
                entry.urls.firstOrNull()?.let { Search.host(it) }?.takeIf { entry.username == null },
            ).firstOrNull()
            if (detail != null) {
                Text(detail, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (entry.hasTotp) Badge("2FA")
        entry.groupName?.let { Badge(it) }
    }
}

@Composable
private fun Badge(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelSmall,
        color = Palette.muted,
        maxLines = 1,
        modifier = Modifier
            .padding(start = 6.dp)
            .clip(CircleShape)
            .background(Palette.raised)
            .padding(horizontal = 8.dp, vertical = 3.dp),
    )
}

@Composable
private fun Empty(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyLarge,
        color = Palette.muted,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 48.dp).testTag("empty"),
    )
}

@Composable
private fun KindRow(title: String, icon: ImageVector, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .clickable(onClick = onClick)
            .padding(vertical = 14.dp, horizontal = 6.dp)
            .testTag("kind:$title"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(40.dp).clip(MaterialTheme.shapes.small).background(Palette.raised),
            contentAlignment = Alignment.Center,
        ) { Icon(icon, contentDescription = null, tint = Palette.accent) }
        Spacer(Modifier.width(14.dp))
        Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text)
    }
}
