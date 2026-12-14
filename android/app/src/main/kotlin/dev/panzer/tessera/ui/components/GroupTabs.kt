package dev.panzer.tessera.ui.components

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.data.GroupFilter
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
fun rememberGroupTabs(groups: List<GroupInfo>, selected: String, onSelected: (String) -> Unit): GroupTabs {
    val order = listOf(ALL_GROUPS) + (if (groups.isNotEmpty()) listOf(UNGROUPED) else emptyList()) + groups.map { it.id }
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
    LaunchedEffect(order) {
        val index = order.indexOf(selected)
        if (index >= 0 && index != pager.currentPage) pager.scrollToPage(index)
    }
    return remember(order, pager, pills, scope) { GroupTabs(order, pager, pills, scope) }
}

@Composable
fun GroupPills(tabs: GroupTabs, entries: List<Entry>, groups: List<GroupInfo>, selected: String, modifier: Modifier = Modifier) {
    LazyRow(
        state = tabs.pills,
        contentPadding = PaddingValues(horizontal = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = modifier,
    ) {
        item { Pill(stringResource(R.string.group_all_count, entries.size), selected == ALL_GROUPS, { tabs.show(ALL_GROUPS) }, tag = "group:all") }
        if (groups.isNotEmpty()) {
            item { Pill(stringResource(R.string.group_general_count, entries.count { it.groupId == null }), selected == UNGROUPED, { tabs.show(UNGROUPED) }, tag = "group:none") }
        }
        items(groups, key = { it.id }) { group ->
            Pill("${group.name}  ${entries.count { it.groupId == group.id }}", selected == group.id, { tabs.show(group.id) }, tag = "group:${group.name}")
        }
    }
}
