package dev.panzer.tessera.ui.screens

import android.text.format.DateUtils
import android.view.HapticFeedbackConstants
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.StickyNote2
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.SyncState
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.quickFields
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.Entry
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VaultScreen(onOpen: (String) -> Unit, onCreate: (Kind, String?) -> Unit, onSettings: () -> Unit, onMessage: (String) -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val groups by vault.groups.collectAsStateWithLifecycle()
    val sync by vault.sync.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var query by rememberSaveable { mutableStateOf("") }
    var filterKey by rememberSaveable { mutableStateOf("all") }
    var choosing by remember { mutableStateOf(false) }
    var quick by remember { mutableStateOf<Entry?>(null) }
    val filter = filterOf(filterKey)
    LaunchedEffect(groups, filterKey) {
        if (filterKey != "all" && filterKey != "none" && groups.none { it.id == filterKey }) filterKey = "all"
    }
    val order = listOf("all") + (if (groups.isNotEmpty()) listOf("none") else emptyList()) + groups.map { it.id }
    val pills = rememberLazyListState()
    LaunchedEffect(filterKey, order.size) {
        val index = order.indexOf(filterKey)
        if (index >= 0) pills.animateScrollToItem((index - 1).coerceAtLeast(0))
    }

    val pager = rememberPagerState(initialPage = order.indexOf(filterKey).coerceAtLeast(0)) { order.size }
    LaunchedEffect(pager, order) {
        snapshotFlow { pager.currentPage }.collect { page -> order.getOrNull(page)?.let { filterKey = it } }
    }
    LaunchedEffect(order) {
        val index = order.indexOf(filterKey)
        if (index >= 0 && index != pager.currentPage) pager.scrollToPage(index)
    }

    fun show(target: String) {
        val index = order.indexOf(target)
        if (index >= 0) scope.launch { pager.animateScrollToPage(index, animationSpec = spring(dampingRatio = 0.9f, stiffness = Spring.StiffnessMediumLow)) }
    }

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
                state = pills,
                contentPadding = PaddingValues(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(bottom = 10.dp),
            ) {
                item { Pill("All  ${entries.size}", filterKey == "all", { show("all") }, tag = "group:all") }
                if (groups.isNotEmpty()) {
                    item { Pill("General  ${entries.count { it.groupId == null }}", filterKey == "none", { show("none") }, tag = "group:none") }
                }
                items(groups, key = { it.id }) { group ->
                    Pill("${group.name}  ${group.count}", filterKey == group.id, { show(group.id) }, tag = "group:${group.name}")
                }
            }
            PullToRefreshBox(
                isRefreshing = sync.running,
                onRefresh = { scope.launch(Dispatchers.Main.immediate) { runCatching { vault.syncNow() }.onFailure { onMessage(describe(it)) } } },
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) {
                HorizontalPager(
                    state = pager,
                    userScrollEnabled = query.isBlank(),
                    key = { order.getOrElse(it) { "" } },
                    modifier = Modifier.fillMaxSize(),
                ) { page ->
                    val key = order.getOrElse(page) { "all" }
                    val visible = Search.filter(entries, query, if (query.isBlank()) filterOf(key) else GroupFilter.All)
                    val named = groups.firstOrNull { it.id == key }?.name
                    LazyColumn(
                        modifier = Modifier.fillMaxSize().testTag(if (page == pager.currentPage) "entries" else "entries:$key"),
                        contentPadding = PaddingValues(bottom = 120.dp),
                    ) {
                        if (visible.isEmpty()) {
                            item {
                                Empty(
                                    when {
                                        entries.isEmpty() -> "Nothing here yet. Tap + to add your first password."
                                        query.isNotBlank() -> "Nothing matches “${query.trim()}”"
                                        named != null -> "Nothing in $named yet. Tap + to add something here."
                                        else -> "Nothing in General yet"
                                    },
                                )
                            }
                        }
                        items(visible, key = { it.id }) { entry ->
                            EntryRow(entry, showGroup = key == "all" || query.isNotBlank(), onLongClick = { quick = entry }) { onOpen(entry.id) }
                        }
                    }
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
                .clickable(role = Role.Button, onClickLabel = "Add") { choosing = true }
                .testTag("add"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Add, contentDescription = "Add", tint = Color.White, modifier = Modifier.size(30.dp))
        }
    }

    quick?.let { entry -> QuickCopy(entry, onDismiss = { quick = null }, onMessage = onMessage) }

    if (choosing) {
        Ungated {
            ModalBottomSheet(onDismissRequest = { choosing = false }, modifier = Modifier.veiled(), containerColor = Palette.surface) {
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
                            onCreate(kind, (filter as? GroupFilter.Group)?.id)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SyncLine(sync: SyncState) {
    val now = rememberNow()
    var fresh by remember { mutableStateOf(false) }
    LaunchedEffect(sync.last) {
        if (sync.last > 0 && sync.error == null && System.currentTimeMillis() - sync.last < FRESH_MILLIS) {
            fresh = true
            delay(FRESH_MILLIS)
            fresh = false
        }
    }
    val color by animateColorAsState(
        when {
            sync.error != null && !sync.running -> Palette.warning
            fresh && !sync.running -> Palette.synced
            else -> Palette.muted
        },
        tween(if (fresh) 250 else 700),
        label = "sync",
    )
    val text = when {
        sync.running -> "Syncing…"
        sync.offline -> "Offline · syncs at home"
        sync.error != null -> "Sync failed · details in Settings"
        sync.last > 0 -> "Synced " + ago(sync.last, now)
        else -> "Not synced yet"
    }
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = color,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(top = 2.dp, bottom = 14.dp).testTag("syncStatus"),
    )
}

@Composable
private fun SearchField(query: String, onChange: (String) -> Unit) {
    val focus = LocalFocusManager.current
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
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Search" }.testTag("search"),
            )
        }
        if (query.isNotEmpty()) {
            Icon(
                Icons.Rounded.Close,
                contentDescription = "Clear search",
                tint = Palette.muted,
                modifier = Modifier.size(20.dp).clickable(role = Role.Button) { onChange("") }.testTag("clearSearch"),
            )
        }
    }
    Spacer(Modifier.height(12.dp))
}

@Composable
private fun EntryRow(entry: Entry, showGroup: Boolean, onLongClick: () -> Unit, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(onClickLabel = "Open", onLongClickLabel = "Copy", onLongClick = onLongClick, onClick = onClick)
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
        if (showGroup) entry.groupName?.let { Badge(it) }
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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QuickCopy(entry: Entry, onDismiss: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val view = LocalView.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var item by remember(entry.id) { mutableStateOf<ItemDetails?>(null) }
    LaunchedEffect(entry.id) { runCatching { vault.item(entry.id) }.onSuccess { item = it }.onFailure { onMessage(describe(it)); onDismiss() } }

    fun copy(label: String, value: String, sensitive: Boolean) {
        view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, sensitive)
        onMessage(Clipboard.copied(label, sensitive))
        onDismiss()
    }

    Ungated {
        ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.veiled(), containerColor = Palette.surface) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp)) {
                Text(entry.title, style = MaterialTheme.typography.titleLarge, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(bottom = 12.dp))
                val fields = item?.fields?.associateBy { it.name }.orEmpty()
                quickFields(entry.kind).forEach { spec ->
                    val value = fields[spec.name]?.value
                    if (!value.isNullOrEmpty()) {
                        KindRow("Copy ${spec.label.lowercase()}", Icons.Rounded.ContentCopy) { copy(spec.label, value, spec.secret) }
                    }
                }
                if (entry.hasTotp) {
                    KindRow("Copy one-time code", Icons.Rounded.ContentCopy) {
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.totp(entry.id) }.onSuccess { copy("One-time code", it.code, true) }.onFailure { onMessage(describe(it)) }
                        }
                    }
                }
                if (item == null) CircularProgressIndicator(Modifier.padding(8.dp).size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
            }
        }
    }
}

private const val FRESH_MILLIS = 1600L

private fun filterOf(key: String): GroupFilter = when (key) {
    "all" -> GroupFilter.All
    "none" -> GroupFilter.Ungrouped
    else -> GroupFilter.Group(key)
}
