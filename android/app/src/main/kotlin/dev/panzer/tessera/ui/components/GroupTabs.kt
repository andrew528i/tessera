package dev.panzer.tessera.ui.components

import android.view.HapticFeedbackConstants
import android.view.ViewConfiguration
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.foundation.gestures.TargetedFlingBehavior
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.ui.theme.Palette
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo

const val ALL_GROUPS = "all"
const val UNGROUPED = "none"

fun groupFilter(key: String): GroupFilter = when (key) {
    ALL_GROUPS -> GroupFilter.All
    UNGROUPED -> GroupFilter.Ungrouped
    else -> GroupFilter.Group(key)
}

class GroupTabs(val order: List<String>, val pager: PagerState, val pills: LazyListState, private val scope: CoroutineScope) {
    fun key(page: Int): String = order.getOrElse(page) { ALL_GROUPS }

    fun show(key: String) {
        val index = order.indexOf(key)
        if (index >= 0) scope.launch { pager.animateScrollToPage(index, animationSpec = spring(dampingRatio = 0.9f, stiffness = Spring.StiffnessMediumLow)) }
    }
}

@Composable
fun rememberGroupFling(state: PagerState): TargetedFlingBehavior {
    val minimum = ViewConfiguration.get(LocalContext.current).scaledMinimumFlingVelocity.toFloat()
    val fallback = PagerDefaults.flingBehavior(state)
    return remember(state, fallback, minimum) {
        object : TargetedFlingBehavior {
            override suspend fun ScrollScope.performFling(initialVelocity: Float, onRemainingDistanceUpdated: (Float) -> Unit): Float {
                if (abs(initialVelocity) >= minimum) {
                    val position = state.currentPage + state.currentPageOffsetFraction
                    val target = (if (initialVelocity > 0f) floor(position) + 1f else ceil(position) - 1f).coerceIn(0f, (state.pageCount - 1).toFloat())
                    val pageSize = (state.layoutInfo.pageSize + state.layoutInfo.pageSpacing).toFloat()
                    if (target != position && pageSize > 0f) {
                        val delta = (target - position) * pageSize
                        var last = 0f
                        animate(0f, delta, animationSpec = tween(220)) { value, _ ->
                            val step = value - last
                            if (step != 0f) scrollBy(step)
                            last = value
                        }
                        return 0f
                    }
                }
                return fallback.run { this@performFling.performFling(initialVelocity, onRemainingDistanceUpdated) }
            }
        }
    }
}

@Composable
fun rememberGroupTabs(groups: List<GroupInfo>, selected: String, onSelected: (String) -> Unit): GroupTabs =
    rememberTabs(listOf(ALL_GROUPS) + (if (groups.isNotEmpty()) listOf(UNGROUPED) else emptyList()) + groups.map { it.id }, selected, onSelected)

@Composable
fun rememberTabs(order: List<String>, selected: String, onSelected: (String) -> Unit): GroupTabs {
    val pills = rememberLazyListState()
    val pager = rememberPagerState(initialPage = order.indexOf(selected).coerceAtLeast(0)) { order.size }
    val scope = rememberCoroutineScope()
    val select by rememberUpdatedState(onSelected)
    LaunchedEffect(selected, order.size) {
        val index = order.indexOf(selected)
        if (index >= 0) pills.animateScrollToItem((index - 1).coerceAtLeast(0))
    }
    LaunchedEffect(pager, order) {
        snapshotFlow { pager.currentPage }.collect { page -> order.getOrNull(page)?.let(select) }
    }
    LaunchedEffect(order, selected) {
        val index = order.indexOf(selected)
        if (index >= 0 && index != pager.currentPage && !pager.isScrollInProgress) pager.scrollToPage(index)
    }
    return remember(order, pager, pills, scope) { GroupTabs(order, pager, pills, scope) }
}

class GroupActions(val onNew: (String?) -> Unit, val onRename: (GroupInfo) -> Unit, val onChoose: (GroupInfo) -> Unit, val onDelete: (GroupInfo) -> Unit, val onCreate: () -> Unit)

@Composable
fun GroupPills(tabs: GroupTabs, entries: List<Entry>, groups: List<GroupInfo>, selected: String, modifier: Modifier = Modifier, actions: GroupActions? = null) {
    if (actions == null) {
        PillRow(tabs, entries, groups, selected, null, modifier)
        return
    }
    val view = LocalView.current
    val reach = with(LocalDensity.current) { PULL_REACH.toPx() }
    val forward = if (LocalLayoutDirection.current == LayoutDirection.Ltr) -1f else 1f
    var pull by remember { mutableFloatStateOf(0f) }
    val ready by remember { derivedStateOf { pull >= reach } }
    val create by rememberUpdatedState(actions.onCreate)
    val connection = remember(reach, forward) {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                val along = available.x * forward
                if (pull <= 0f || along >= 0f) return Offset.Zero
                val before = pull
                pull = (pull + along * PULL_RESISTANCE).coerceAtLeast(0f)
                return Offset((pull - before) / PULL_RESISTANCE * forward, 0f)
            }

            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                val along = available.x * forward
                if (source != NestedScrollSource.UserInput || along <= 0f) return Offset.Zero
                val before = pull
                pull += along * PULL_RESISTANCE
                if (before < reach && pull >= reach) view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
                return Offset(available.x, 0f)
            }

            override suspend fun onPreFling(available: Velocity): Velocity {
                if (pull <= 0f) return Velocity.Zero
                if (pull >= reach) create()
                animate(pull, 0f, animationSpec = spring(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = Spring.StiffnessMediumLow)) { value, _ -> pull = value }
                return available
            }
        }
    }
    val newGroup = stringResource(R.string.settings_new_group)
    Box(
        modifier
            .nestedScroll(connection)
            .semantics { customActions = listOf(CustomAccessibilityAction(newGroup) { create(); true }) },
    ) {
        PillRow(tabs, entries, groups, selected, actions, Modifier.graphicsLayer { translationX = pull * forward })
        Box(
            Modifier
                .align(Alignment.CenterEnd)
                .padding(end = 16.dp)
                .size(PULL_MARK)
                .graphicsLayer {
                    val progress = (pull / reach).coerceIn(0f, 1f)
                    alpha = progress
                    scaleX = 0.6f + 0.4f * progress
                    scaleY = scaleX
                }
                .clip(CircleShape)
                .background(if (ready) Palette.accent else Palette.raised)
                .testTag("pullNewGroup"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Add, contentDescription = null, tint = if (ready) Color.White else Palette.text, modifier = Modifier.size(20.dp))
        }
    }
}

@Composable
private fun PillRow(tabs: GroupTabs, entries: List<Entry>, groups: List<GroupInfo>, selected: String, actions: GroupActions?, modifier: Modifier) {
    LazyRow(
        state = tabs.pills,
        contentPadding = PaddingValues(horizontal = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = modifier.testTag("groupPills"),
    ) {
        item { GroupPill(stringResource(R.string.group_all_count, entries.size), selected == ALL_GROUPS, "group:all", null, actions) { tabs.show(ALL_GROUPS) } }
        if (groups.isNotEmpty()) {
            item { GroupPill(stringResource(R.string.group_general_count, entries.count { it.groupId == null }), selected == UNGROUPED, "group:none", null, actions, ungrouped = true) { tabs.show(UNGROUPED) } }
        }
        items(groups, key = { it.id }) { group ->
            GroupPill("${group.name}  ${entries.count { it.groupId == group.id }}", selected == group.id, "group:${group.name}", group, actions) { tabs.show(group.id) }
        }
    }
}

@Composable
private fun GroupPill(text: String, selected: Boolean, tag: String, group: GroupInfo?, actions: GroupActions?, ungrouped: Boolean = false, onClick: () -> Unit) {
    if (actions == null) {
        Pill(text, selected, onClick, tag = tag)
        return
    }
    var pressed by remember { mutableStateOf(false) }
    val choices = listOfNotNull(
        HoldChoice("", stringResource(if (group != null || ungrouped) R.string.vault_new_entry_here else R.string.vault_new_entry), false, "groupMenu:new", icon = Icons.Rounded.Add),
        group?.let { HoldChoice("", stringResource(R.string.vault_choose_entries), false, "groupMenu:choose", icon = Icons.Rounded.Checklist) },
        group?.let { HoldChoice("", stringResource(R.string.settings_rename), false, "groupMenu:rename", icon = Icons.Rounded.Edit) },
        group?.let { HoldChoice("", stringResource(R.string.settings_delete_group_button), false, "groupMenu:delete", icon = Icons.Rounded.Delete, color = Palette.danger) },
    )
    HoldMenu(
        actionLabel = stringResource(
            when {
                group != null -> R.string.settings_edit_group
                ungrouped -> R.string.vault_new_entry_here
                else -> R.string.vault_new_entry
            },
        ),
        choices = { choices },
        onChoose = { index ->
            when (index) {
                0 -> actions.onNew(group?.id)
                1 -> group?.let(actions.onChoose)
                2 -> group?.let(actions.onRename)
                3 -> group?.let(actions.onDelete)
            }
        },
        onOpenChange = { pressed = it },
    ) { hold ->
        Pill(text, selected || pressed, onClick, modifier = hold, tag = tag)
    }
}

private const val PULL_RESISTANCE = 0.5f
private val PULL_REACH = 64.dp
private val PULL_MARK = 36.dp
