package dev.panzer.tessera.ui.screens

import android.content.Context
import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.StickyNote2
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.PriorityHigh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.Features
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.NoPeers
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.SyncState
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.openNewerFormatUpdate
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.EntryLines
import dev.panzer.tessera.ui.components.GroupActions
import dev.panzer.tessera.ui.components.GroupPills
import dev.panzer.tessera.ui.components.HoldChoice
import dev.panzer.tessera.ui.components.HoldMenu
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SearchField
import dev.panzer.tessera.ui.components.pressedScale
import dev.panzer.tessera.ui.components.scaled
import dev.panzer.tessera.ui.rememberFound
import dev.panzer.tessera.ui.rememberSearch
import dev.panzer.tessera.ui.components.SelectableRow
import dev.panzer.tessera.ui.components.StatusMark
import dev.panzer.tessera.ui.components.TagChip
import dev.panzer.tessera.ui.components.UNGROUPED
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.groupFilter
import dev.panzer.tessera.ui.components.heldTint
import dev.panzer.tessera.ui.components.offlineLine
import dev.panzer.tessera.ui.components.waitingLine
import dev.panzer.tessera.ui.components.rememberGroupFling
import dev.panzer.tessera.ui.components.rememberGroupTabs
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.quickFields
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TagShape
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind
import uniffi.tessera.Tag
import uniffi.tessera.maskedValue
import uniffi.tessera.shownValue

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VaultScreen(onOpen: (String) -> Unit, onCreate: (Kind, String?) -> Unit, onChooseEntries: (String) -> Unit, onSettings: () -> Unit, onPermissions: () -> Unit, onStep: (NextStep) -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val loaded by vault.loaded.collectAsStateWithLifecycle()
    val groups by vault.groups.collectAsStateWithLifecycle()
    val sync by vault.sync.collectAsStateWithLifecycle()
    val newerFormat by vault.newerFormat.collectAsStateWithLifecycle()
    val hiddenInfo by vault.hiddenInfo.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var query by app.filters.query
    var filterKey by app.filters.group
    var tagName by app.filters.tag
    var searching by remember { mutableStateOf(false) }
    var choosing by remember { mutableStateOf(false) }
    var choosingGroup by remember { mutableStateOf<String?>(null) }
    var creatingGroup by remember { mutableStateOf(false) }
    var editingGroup by remember { mutableStateOf<GroupInfo?>(null) }
    var deletingGroup by remember { mutableStateOf<GroupInfo?>(null) }
    var newerFormatHelp by remember { mutableStateOf(false) }
    var pulling by remember { mutableStateOf(false) }
    var selecting by remember { mutableStateOf(false) }
    var selectedIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    var pickingGroup by remember { mutableStateOf(false) }
    var movingToNew by remember { mutableStateOf(false) }
    val header = remember(scope) { Collapsing(scope) }
    val actions = remember {
        GroupActions(
            onNew = { group ->
                choosingGroup = group
                choosing = true
            },
            onRename = { editingGroup = it },
            onChoose = { onChooseEntries(it.id) },
            onDelete = { deletingGroup = it },
            onCreate = { creatingGroup = true },
        )
    }
    fun leaveSelection() {
        selecting = false
        selectedIds = emptySet()
    }
    BackHandler(enabled = selecting && !pickingGroup && !movingToNew) { leaveSelection() }
    val filter = groupFilter(filterKey)
    val tags = remember(entries) { entries.flatMap { it.tags }.distinct().sorted() }
    val tag = tags.firstOrNull { it.name == tagName }
    val narrowed = query.isNotBlank() || tag != null
    BackHandler(enabled = !selecting && (query.isNotEmpty() || tag != null)) {
        query = ""
        tagName = null
    }
    LaunchedEffect(entries) {
        if (selectedIds.isNotEmpty()) {
            val alive = entries.map { it.id }.toSet()
            val kept = selectedIds.filter { it in alive }.toSet()
            if (kept.size != selectedIds.size) selectedIds = kept
        }
    }
    LaunchedEffect(groups, filterKey) {
        if (vault.stage.value == Stage.Unlocked && filterKey != ALL_GROUPS && filterKey != UNGROUPED && groups.none { it.id == filterKey }) filterKey = ALL_GROUPS
    }
    val tabs = rememberGroupTabs(groups, filterKey) { if (!selecting && vault.stage.value == Stage.Unlocked) filterKey = it }
    val currentKey = tabs.key(tabs.pager.currentPage)
    val visibleNow = rememberSearch(
        vault,
        entries,
        query,
        if (narrowed) GroupFilter.All else groupFilter(currentKey),
        tag,
        label = { Tags.label(context, it) },
        onError = { onMessage(describe(context, it)) },
    )

    val steps = rememberNextSteps(empty = loaded && entries.isEmpty())
    val add = stringResource(R.string.vault_add)
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            AnimatedContent(
                targetState = selecting,
                transitionSpec = { fadeIn(tween(HEADER_MILLIS)) togetherWith fadeOut(tween(HEADER_MILLIS)) },
                modifier = Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp),
                label = "header",
            ) { selectingNow ->
                if (selectingNow) {
                    Column(Modifier.testTag("selectionBar")) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            IconAction(Icons.Rounded.Close, stringResource(R.string.vault_selected_close), onClick = { leaveSelection() }, tint = Palette.text, tag = "selectionClose")
                            Text(
                                stringResource(R.string.vault_selected_count, selectedIds.size),
                                style = MaterialTheme.typography.titleLarge,
                                color = Palette.text,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f).padding(start = 4.dp).testTag("selectionCount"),
                            )
                            val allSelected = visibleNow.isNotEmpty() && visibleNow.all { it.id in selectedIds }
                            QuietButton(
                                stringResource(if (allSelected) R.string.import_select_none else R.string.import_select_all),
                                onClick = {
                                    val ids = visibleNow.map { it.id }.toSet()
                                    selectedIds = if (allSelected) emptySet() else ids
                                },
                                color = Palette.accent,
                                tag = "selectionAll",
                            )
                        }
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 6.dp)) {
                            QuietButton(
                                stringResource(R.string.vault_move_to_group),
                                onClick = { if (selectedIds.isNotEmpty()) pickingGroup = true },
                                color = Palette.accent,
                                tag = "selectionMove",
                                flush = true,
                                enabled = selectedIds.isNotEmpty(),
                            )
                            Spacer(Modifier.width(18.dp))
                            QuietButton(
                                stringResource(R.string.item_move_to_trash),
                                onClick = {
                                    val ids = selectedIds.toList()
                                    if (ids.isEmpty()) return@QuietButton
                                    scope.launch(Dispatchers.Main.immediate) {
                                        runCatching { vault.trashMany(ids) }
                                            .onSuccess {
                                                val text = resources.getQuantityString(R.plurals.vault_moved_to_trash, ids.size, ids.size)
                                                leaveSelection()
                                                onUndoable(text) { vault.restoreMany(ids) }
                                            }
                                            .onFailure { onMessage(describe(context, it)) }
                                    }
                                },
                                color = Palette.danger,
                                tag = "selectionTrash",
                                flush = true,
                                enabled = selectedIds.isNotEmpty(),
                            )
                        }
                    }
                } else {
                    Row(Modifier.padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Mark(28.dp, Modifier.testTag("titleMark"))
                                Spacer(Modifier.width(10.dp))
                                Text("Tessera", style = MaterialTheme.typography.displaySmall, color = Palette.text, modifier = Modifier.testTag("titleText"))
                            }
                            SyncLine(sync, newerFormat = newerFormat, onNewerFormat = { newerFormatHelp = true })
                        }
                        IconAction(Icons.Rounded.Lock, stringResource(R.string.vault_lock), onClick = { vault.lock() }, tint = Palette.muted, tag = "lock")
                        IconAction(Icons.Rounded.Settings, stringResource(R.string.vault_settings), onClick = onSettings, tint = Palette.muted, tag = "settings")
                    }
                }
            }
            Column(
                Modifier
                    .clipToBounds()
                    .layout { measurable, constraints ->
                        val placeable = measurable.measure(constraints)
                        header.height = placeable.height.toFloat()
                        val shift = header.offset.roundToInt().coerceAtLeast(-placeable.height)
                        layout(placeable.width, placeable.height + shift) { placeable.place(0, shift) }
                    },
            ) {
                val waiting = hiddenInfo?.takeIf { it.waitingForDevices }
                if (waiting != null) {
                    Text(hiddenWaiting(waiting), style = MaterialTheme.typography.bodyMedium, color = Palette.warning, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 6.dp).testTag("hiddenWarning"))
                } else if (hiddenInfo?.weakerDeniability == true) {
                    Text(stringResource(R.string.hidden_warning_size), style = MaterialTheme.typography.bodyMedium, color = Palette.warning, modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 6.dp).testTag("hiddenWarning"))
                }
                if (steps?.isEmpty() == true) TurnOnReminder(onPermissions)
                SearchField(query, onFocus = { searching = it }) { query = it }
                TagFilter(searching || query.isNotEmpty() || tag != null, tags, entries, tag) { tagName = it?.name }
                GroupPills(tabs, entries, groups, filterKey, Modifier.padding(bottom = 10.dp), if (selecting) null else actions)
            }
            PullToRefreshBox(
                isRefreshing = pulling,
                onRefresh = {
                    scope.launch(Dispatchers.Main.immediate) {
                        if (!vault.anyoneReachable()) {
                            onMessage(describe(context, NoPeers()))
                            return@launch
                        }
                        pulling = true
                        runCatching { vault.syncNow(manual = true) }.onFailure { onMessage(describe(context, it)) }
                        pulling = false
                    }
                },
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) {
                HorizontalPager(
                    state = tabs.pager,
                    userScrollEnabled = !narrowed && !selecting,
                    flingBehavior = rememberGroupFling(tabs.pager),
                    key = { tabs.order.getOrElse(it) { "" } },
                    modifier = Modifier.fillMaxSize(),
                ) { page ->
                    val key = tabs.key(page)
                    val found = rememberFound(
                        vault,
                        entries,
                        query,
                        if (narrowed) GroupFilter.All else groupFilter(key),
                        tag,
                        label = { Tags.label(context, it) },
                        onError = { onMessage(describe(context, it)) },
                    )
                    val named = groups.firstOrNull { it.id == key }?.name
                    val rows = if (loaded) found.entries else emptyList()
                    val empty: EmptyState? = when {
                        rows.isNotEmpty() || !loaded || !found.current -> null
                        query.isNotBlank() -> EmptyState.NoMatches(query.trim())
                        tag != null -> EmptyState.Tagged(Tags.label(context, tag))
                        named != null -> EmptyState.Group
                        key == UNGROUPED -> EmptyState.General
                        entries.isEmpty() -> EmptyState.Vault
                        else -> EmptyState.General
                    }
                    val list = rememberLazyListState()
                    val connection = remember(list) { header.connection(list) }
                    if (page == tabs.pager.currentPage) {
                        LaunchedEffect(list) { snapshotFlow { list.canScrollBackward }.collect { if (!it) header.show() } }
                    }
                    LazyColumn(
                        state = list,
                        modifier = Modifier.fillMaxSize().nestedScroll(connection).testTag(if (page == tabs.pager.currentPage) "entries" else "entries:$key"),
                        contentPadding = PaddingValues(bottom = if (rows.isEmpty() || selecting) 0.dp else 120.dp),
                    ) {
                        if (!steps.isNullOrEmpty() && key == ALL_GROUPS && !narrowed && !selecting) {
                            item(key = "nextSteps") {
                                NextSteps(
                                    steps,
                                    onStep = onStep,
                                    onClose = { step ->
                                        scope.launch(Dispatchers.Main.immediate) {
                                            if (step == NextStep.Autofill) app.settings.decline(Grants(context).missing)
                                            app.settings.closeStep(step.name)
                                        }
                                    },
                                    onHide = {
                                        scope.launch(Dispatchers.Main.immediate) {
                                            app.settings.decline(Grants(context).missing)
                                            app.settings.setSetupSeen(SETUP_VERSION)
                                        }
                                    },
                                )
                            }
                        }
                        if (empty != null) {
                            item {
                                when (empty) {
                                    EmptyState.Vault -> EmptyVault(if (steps.isNullOrEmpty()) Modifier.fillParentMaxSize() else Modifier.fillParentMaxWidth().padding(top = 28.dp)) { onCreate(Kind.LOGIN, null) }
                                    is EmptyState.NoMatches -> Empty(stringResource(R.string.vault_no_matches, empty.query))
                                    is EmptyState.Tagged -> Empty(stringResource(R.string.vault_nothing_tagged, empty.name))
                                    EmptyState.Group -> EmptyGroup(Modifier.fillParentMaxSize(), onChoose = { onChooseEntries(key) }, onAdd = { onCreate(Kind.LOGIN, key) })
                                    EmptyState.General -> Empty(stringResource(R.string.vault_empty_general))
                                }
                            }
                        }
                        items(rows, key = if (found.searched) { entry -> entry.id } else null) { entry ->
                            EntryRow(
                                entry,
                                showGroup = key == ALL_GROUPS || narrowed,
                                selecting = selecting,
                                selected = entry.id in selectedIds,
                                onToggle = {
                                    selectedIds = if (entry.id in selectedIds) selectedIds - entry.id else selectedIds + entry.id
                                },
                                onSelect = {
                                    selecting = true
                                    selectedIds = selectedIds + entry.id
                                },
                                onMessage = onMessage,
                            ) { onOpen(entry.id) }
                        }
                    }
                }
            }
        }
        AnimatedVisibility(
            visible = !selecting,
            enter = scaleIn(initialScale = 0.6f) + fadeIn(),
            exit = scaleOut(targetScale = 0.6f) + fadeOut(),
            modifier = Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(24.dp),
        ) {
            val source = remember { MutableInteractionSource() }
            Box(
                modifier = Modifier
                    .scaled(pressedScale(source, pressed = 0.9f))
                    .size(62.dp)
                    .clip(CircleShape)
                    .background(Palette.accent)
                    .clickable(interactionSource = source, indication = LocalIndication.current, role = Role.Button, onClickLabel = add) {
                        choosingGroup = (filter as? GroupFilter.Group)?.id
                        choosing = true
                    }
                    .testTag("add"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Add, contentDescription = add, tint = Color.White, modifier = Modifier.size(30.dp))
            }
        }
    }


    if (choosing) {
        Ungated {
            ModalBottomSheet(onDismissRequest = { choosing = false }, modifier = Modifier.veiled(), containerColor = Palette.surface) {
                Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp)) {
                    Text(stringResource(R.string.vault_new), style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.padding(bottom = 12.dp))
                    listOfNotNull(
                        Kind.LOGIN to Icons.Rounded.Key,
                        Kind.NOTE to Icons.AutoMirrored.Rounded.StickyNote2,
                        Kind.CARD to Icons.Rounded.CreditCard,
                        (Kind.SSH to Icons.Rounded.Terminal).takeIf { Features.SSH_KEYS },
                    ).forEach { (kind, icon) ->
                        KindRow(stringResource(kindNames.getValue(kind)), icon) {
                            choosing = false
                            onCreate(kind, choosingGroup)
                        }
                    }
                }
            }
        }
    }

    fun moveSelected(groupId: String?, name: String?, created: Boolean = false) {
        val ids = selectedIds.toList()
        val previous = entries.filter { it.id in selectedIds }.associate { it.id to it.groupId }
        if (ids.isEmpty()) return
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.moveMany(ids, groupId) }
                .onSuccess {
                    val text = when {
                        name == null -> resources.getQuantityString(R.plurals.vault_moved_to_general, ids.size, ids.size)
                        created -> resources.getQuantityString(R.plurals.vault_moved_to_new_group, ids.size, ids.size, name)
                        else -> resources.getQuantityString(R.plurals.vault_moved_to_group, ids.size, ids.size, name)
                    }
                    leaveSelection()
                    onUndoable(text) { vault.moveAll(previous) }
                }
                .onFailure { onMessage(describe(context, it)) }
        }
    }

    if (pickingGroup) {
        val currentGroups = entries.filter { it.id in selectedIds }.map { it.groupId }.toSet()
        val sameGroup = currentGroups.size == 1
        val commonGroup = currentGroups.singleOrNull()
        fun moveTo(groupId: String?, name: String?) {
            pickingGroup = false
            moveSelected(groupId, name)
        }
        Ungated {
            ModalBottomSheet(onDismissRequest = { pickingGroup = false }, modifier = Modifier.veiled(), containerColor = Palette.surface) {
                Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp)) {
                    Text(stringResource(R.string.vault_move_to_group), style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.padding(bottom = 8.dp))
                    if (!sameGroup || commonGroup != null) {
                        GroupChoiceRow(stringResource(R.string.entry_general), "moveTo:none") { moveTo(null, null) }
                    }
                    groups.forEach { group ->
                        if (!sameGroup || commonGroup != group.id) {
                            GroupChoiceRow(group.name, "moveTo:${group.name}") { moveTo(group.id, group.name) }
                        }
                    }
                    GroupChoiceRow(stringResource(R.string.vault_move_new_group), "moveTo:new", Icons.Rounded.Add) {
                        pickingGroup = false
                        movingToNew = true
                    }
                }
            }
        }
    }

    if (creatingGroup) NewGroupDialog(onDismiss = { creatingGroup = false }, onMessage = onMessage, onCreated = { id, _ -> filterKey = id })
    if (movingToNew) NewGroupDialog(onDismiss = { movingToNew = false }, onMessage = onMessage, announce = false, onCreated = { id, name -> moveSelected(id, name, created = true) })
    editingGroup?.let { GroupEditor(it, onDismiss = { editingGroup = null }, onMessage = onMessage) }
    deletingGroup?.let { GroupDeletion(it, onDone = { deletingGroup = null }, onMessage = onMessage, onUndoable = onUndoable) }
    if (newerFormatHelp) {
        Ungated {
            AlertDialog(
                onDismissRequest = { newerFormatHelp = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.newer_format_title), color = Palette.text) },
                text = { Text(stringResource(R.string.newer_format_text), color = Palette.muted, modifier = Modifier.testTag("newerFormatHelp")) },
                dismissButton = {
                    TextButton(onClick = { newerFormatHelp = false }, modifier = Modifier.testTag("newerFormatLater")) {
                        Text(stringResource(R.string.newer_format_later), color = Palette.muted)
                    }
                },
                confirmButton = {
                    TextButton(onClick = {
                        newerFormatHelp = false
                        openNewerFormatUpdate(context)
                    }, modifier = Modifier.testTag("newerFormatUpdate")) {
                        Text(stringResource(R.string.newer_format_update), color = Palette.accent)
                    }
                },
            )
        }
    }
}

private sealed interface EmptyState {
    data object Vault : EmptyState
    data class NoMatches(val query: String) : EmptyState
    data class Tagged(val name: String) : EmptyState
    data object Group : EmptyState
    data object General : EmptyState
}

private class Collapsing(private val scope: CoroutineScope) {
    var offset by mutableFloatStateOf(0f)
    var height = 0f
    private var showing: Job? = null

    fun show() {
        if (offset == 0f || showing?.isActive == true) return
        showing = scope.launch { animate(offset, 0f) { value, _ -> offset = value } }
    }

    fun connection(list: LazyListState) = object : NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
            val delta = available.y
            if (delta == 0f || (delta < 0f && !list.canScrollBackward)) return Offset.Zero
            val before = offset
            offset = (offset + delta).coerceIn(-height, 0f)
            if (offset != before) showing?.cancel()
            return Offset(0f, offset - before)
        }
    }
}

@Composable
private fun SyncLine(sync: SyncState, newerFormat: Boolean, onNewerFormat: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val now = rememberNow()
    var fresh by remember { mutableStateOf(false) }
    LaunchedEffect(sync.last) {
        if (sync.last > 0 && sync.error == null && System.currentTimeMillis() - sync.last < FRESH_MILLIS) {
            fresh = true
            delay(FRESH_MILLIS)
            fresh = false
        }
    }
    val stale = sync.last > 0 && now - sync.last > STALE_MILLIS
    val waiting = waitingLine(context, sync)
    val offline = waiting ?: offlineLine(context, sync, now)
    val color by animateColorAsState(
        when {
            newerFormat -> Palette.warning
            (sync.error != null || (stale && offline == null)) && !sync.running -> Palette.warning
            fresh && !sync.running && offline == null -> Palette.synced
            else -> Palette.muted
        },
        tween(if (fresh) 250 else 700),
        label = "sync",
    )
    val text = when {
        newerFormat -> stringResource(R.string.sync_newer_format)
        sync.running -> stringResource(R.string.sync_running)
        sync.error != null -> stringResource(R.string.sync_failed)
        offline != null -> offline
        stale -> stringResource(R.string.sync_stale, ago(context, sync.last, now))
        sync.last > 0 -> stringResource(R.string.sync_synced, ago(context, sync.last, now))
        else -> stringResource(R.string.sync_never)
    }
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = color,
        maxLines = if (newerFormat || waiting != null) 2 else 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .padding(top = 2.dp)
            .then(if (newerFormat) Modifier.clickable(role = Role.Button, onClick = onNewerFormat) else Modifier)
            .testTag("syncStatus"),
    )
}

private class Copyable(val name: String, val label: String, val value: String, val secret: Boolean, val expiresAt: Long? = null, val period: Long = 30)

private suspend fun copyable(context: Context, entry: Entry): List<Copyable> {
    val vault = TesseraApplication.of(context).vault
    val fields = vault.item(entry.id).fields.associate { it.name to it.value }
    val plain = quickFields(entry.kind, entry.tags).mapNotNull { spec ->
        fields[spec.name]?.takeIf { it.isNotEmpty() }?.let { Copyable(spec.name, context.getString(spec.label), it, spec.secret) }
    }
    val code = if (entry.hasTotp) {
        val current = vault.totp(entry.id)
        Copyable(TOTP, context.getString(R.string.vault_one_time_code), current.code, true, System.currentTimeMillis() + current.remaining.toLong() * 1000, current.period.toLong())
    } else {
        null
    }
    return plain + listOfNotNull(code)
}

@Composable
private fun EntryRow(
    entry: Entry,
    showGroup: Boolean,
    selecting: Boolean,
    selected: Boolean,
    onToggle: () -> Unit,
    onSelect: () -> Unit,
    onMessage: (String) -> Unit,
    onClick: () -> Unit,
) {
    val context = LocalContext.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    var copies by remember { mutableStateOf<List<Copyable>>(emptyList()) }
    val ending by produceState<String?>(null, entry.id, entry.modified) {
        if (entry.kind == Kind.CARD) {
            value = runCatching { TesseraApplication.of(context).vault.item(entry.id).fields.firstOrNull { it.name == CARD_NUMBER }?.value }
                .getOrNull()
                ?.takeIf { number -> number.count(Char::isDigit) > 4 }
                ?.let { number -> maskedValue(CARD_NUMBER, number) }
        }
    }
    if (selecting) {
        SelectableRow(
            title = entry.title.ifBlank { stringResource(R.string.vault_untitled) },
            detail = ending ?: entry.username ?: entry.urls.firstNotNullOfOrNull { Search.site(it) },
            websites = entry.urls,
            checked = selected,
            onToggle = onToggle,
            onHold = if (!selected) onToggle else null,
            tag = "entry:${entry.title}",
            tags = entry.tags,
            badge = if (showGroup) entry.groupName?.let { name -> { Badge(name, Modifier.widthIn(max = 140.dp)) } } else null,
        )
        return
    }
    var held by remember { mutableStateOf(false) }
    val selectLabel = stringResource(R.string.vault_select)
    HoldMenu(
        actionLabel = stringResource(R.string.vault_copy),
        choices = {
            copies = runCatching { copyable(context, entry) }.getOrElse {
                onMessage(describe(context, it))
                emptyList()
            }
            listOf(HoldChoice("", selectLabel, false, "hold:select", icon = Icons.Rounded.Checklist)) +
                copies.map { HoldChoice(it.label, if (it.secret && it.name != TOTP) maskedValue(it.name, it.value) else shownValue(it.name, it.value), it.secret, "copy:${it.name}", it.expiresAt, it.period) }
        },
        onChoose = { index ->
            if (index == 0) {
                onSelect()
                return@HoldMenu
            }
            copies.getOrNull(index - 1)?.let { copy ->
                scope.launch(Dispatchers.Main.immediate) {
                    val vault = TesseraApplication.of(context).vault
                    runCatching { if (copy.name == TOTP) vault.totp(entry.id).code else copy.value }
                        .onSuccess { value ->
                            view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                            Clipboard.copy(context, value, copy.secret)
                            vault.markUsed(entry.id)
                            onMessage(Clipboard.copied(context, copy.label, copy.secret))
                        }
                        .onFailure { onMessage(describe(context, it)) }
                }
            }
        },
        onOpenChange = { held = it },
    ) { hold ->
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .then(hold)
                .background(heldTint(held))
                .clickable(onClickLabel = stringResource(R.string.vault_open), onClick = onClick)
                .padding(horizontal = 20.dp, vertical = 10.dp)
                .testTag("entry:${entry.title}"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Avatar(entry.title, websites = entry.urls)
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                EntryLines(
                    entry.title.ifBlank { stringResource(R.string.vault_untitled) },
                    entry.tags,
                    ending ?: entry.username ?: entry.urls.firstNotNullOfOrNull { Search.site(it) },
                )
            }
            if (showGroup) entry.groupName?.let { Badge(it) }
        }
    }
}

@Composable
private fun TurnOnReminder(onPermissions: () -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val settings by app.settings.values.collectAsStateWithLifecycle(null)
    val grants = rememberGrants(context)
    val scope = rememberCoroutineScope()
    val declined = settings?.declined ?: return
    LaunchedEffect(grants, declined) {
        val given = declined - grants.missing
        if (given.isNotEmpty()) app.settings.forgetDeclined(given)
    }
    val asking = grants.missing - declined
    if (asking.isEmpty()) return
    val service = asking == setOf(Prompts.SERVICE)
    val names = asking.map { stringResource(promptName(it, grants.unified)) }
    Panel(Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 6.dp).testTag("reminder")) {
        Row(Modifier.padding(start = 16.dp, top = 14.dp), verticalAlignment = Alignment.Top) {
            StatusMark(if (service) Icons.Rounded.Key else Icons.Rounded.PriorityHigh, Palette.warning)
            Column(Modifier.padding(start = 14.dp, end = 8.dp, bottom = 4.dp)) {
                Text(
                    stringResource(
                        when {
                            !service -> R.string.reminder_missing_title
                            grants.unified -> R.string.reminder_both_title
                            else -> R.string.reminder_autofill_title
                        },
                    ),
                    style = MaterialTheme.typography.titleMedium,
                    color = Palette.text,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    when {
                        !service -> names.joinToString(", ")
                        grants.unified -> stringResource(R.string.service_hint)
                        else -> stringResource(R.string.reminder_text)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    QuietButton(
                        stringResource(R.string.reminder_later),
                        onClick = { scope.launch(Dispatchers.Main.immediate) { app.settings.decline(asking) } },
                        color = Palette.muted,
                        tag = "reminderLater",
                    )
                    QuietButton(
                        stringResource(if (service) R.string.reminder_turn_on else R.string.reminder_review),
                        onClick = if (service) grants::chooseService else onPermissions,
                        tag = "reminderTurnOn",
                    )
                }
            }
        }
    }
}

private fun promptName(prompt: String, unified: Boolean): Int = when (prompt) {
    Prompts.SERVICE -> if (unified) R.string.setup_service_title else R.string.setup_autofill_title
    Prompts.NETWORK -> R.string.setup_network_title
    Prompts.SMS -> R.string.setup_sms_title
    else -> R.string.setup_notifications_title
}

@Composable
private fun TagFilter(visible: Boolean, tags: List<Tag>, entries: List<Entry>, selected: Tag?, onPick: (Tag?) -> Unit) {
    AnimatedVisibility(
        visible = visible && tags.isNotEmpty(),
        enter = expandVertically() + fadeIn(),
        exit = shrinkVertically() + fadeOut(),
    ) {
        LazyRow(
            contentPadding = PaddingValues(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.padding(bottom = 10.dp).testTag("tagFilter"),
        ) {
            items(tags, key = { it.name }) { tag ->
                TagChip(tag, entries.count { tag in it.tags }, tag == selected) { onPick(tag.takeIf { it != selected }) }
            }
        }
    }
}

@Composable
internal fun Badge(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelSmall,
        color = Palette.muted,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .padding(start = 6.dp)
            .clip(TagShape)
            .background(Palette.raised)
            .padding(horizontal = 8.dp, vertical = 3.dp),
    )
}

@Composable
private fun EmptyVault(modifier: Modifier, onAdd: () -> Unit) {
    Column(
        modifier.padding(horizontal = 40.dp).testTag("emptyVault"),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Mark(56.dp)
        Spacer(Modifier.height(28.dp))
        Text(stringResource(R.string.vault_empty_title), style = MaterialTheme.typography.headlineSmall, color = Palette.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.vault_empty_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(28.dp))
        PrimaryButton(stringResource(R.string.vault_empty_add), onClick = onAdd, tag = "addFirstLogin")
        Spacer(Modifier.height(72.dp))
    }
}

@Composable
private fun EmptyGroup(modifier: Modifier, onChoose: () -> Unit, onAdd: () -> Unit) {
    Column(
        modifier.padding(horizontal = 40.dp).testTag("emptyGroup"),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Mark(56.dp)
        Spacer(Modifier.height(28.dp))
        Text(stringResource(R.string.vault_empty_group_title), style = MaterialTheme.typography.headlineSmall, color = Palette.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.vault_empty_group_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(28.dp))
        PrimaryButton(stringResource(R.string.vault_empty_group_choose), onClick = onChoose, tag = "chooseEntries")
        QuietButton(stringResource(R.string.vault_new_entry_here), onClick = onAdd, tag = "emptyGroupAdd")
        Spacer(Modifier.height(72.dp))
    }
}

@Composable
internal fun Empty(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyLarge,
        color = Palette.muted,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 48.dp).testTag("empty"),
    )
}

@Composable
private fun GroupChoiceRow(title: String, tag: String, icon: ImageVector? = null, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 14.dp, horizontal = 6.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = Palette.accent, modifier = Modifier.size(22.dp))
            Spacer(Modifier.width(12.dp))
        }
        Text(title, style = MaterialTheme.typography.titleMedium, color = if (icon != null) Palette.accent else Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun KindRow(title: String, icon: ImageVector, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .clickable(role = Role.Button, onClick = onClick)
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

private const val FRESH_MILLIS = 1600L
private const val HEADER_MILLIS = 180
private const val STALE_MILLIS = 3 * 24 * 60 * 60_000L
