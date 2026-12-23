package dev.panzer.tessera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Vault
import kotlinx.coroutines.delay
import uniffi.tessera.Entry
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException

const val SEARCH_DEBOUNCE_MILLIS = 120L

private class SearchSnapshot(val entries: List<Entry>, val group: GroupFilter, val tag: Tag?, val found: List<Entry>, val searched: Boolean)

class Found(val entries: List<Entry>, val searched: Boolean, val current: Boolean)

@Composable
fun rememberSearch(
    vault: Vault,
    entries: List<Entry>,
    query: String,
    group: GroupFilter = GroupFilter.All,
    tag: Tag? = null,
    label: (Tag) -> String? = { null },
    onError: (Throwable) -> Unit = {},
): List<Entry> = rememberFound(vault, entries, query, group, tag, label, onError).entries

@Composable
fun rememberFound(
    vault: Vault,
    entries: List<Entry>,
    query: String,
    group: GroupFilter = GroupFilter.All,
    tag: Tag? = null,
    label: (Tag) -> String? = { null },
    onError: (Throwable) -> Unit = {},
): Found {
    val narrowed = remember(entries, group, tag) { Search.narrow(entries, group, tag) }
    val scope = "$group|$tag|$query"
    var snapshot by remember {
        val known = vault.searchOrders[scope]
        mutableStateOf(SearchSnapshot(entries, group, tag, known?.let { ordered(narrowed, it) } ?: narrowed, searched = known != null))
    }
    val currentLabel by rememberUpdatedState(label)
    val currentError by rememberUpdatedState(onError)
    LaunchedEffect(vault, entries, query, group, tag) {
        if (query.isNotBlank()) delay(SEARCH_DEBOUNCE_MILLIS)
        try {
            val found = Search.filter(vault, entries, query, group, tag, label = { currentLabel(it) })
            vault.searchOrders[scope] = found.map { it.id }
            snapshot = SearchSnapshot(entries, group, tag, found, searched = true)
        } catch (_: TesseraException.Locked) {
        } catch (_: TesseraException.Rekeyed) {
        } catch (error: Throwable) {
            snapshot = SearchSnapshot(entries, group, tag, Search.narrow(entries, group, tag), searched = true)
            currentError(error)
        }
    }
    val current = snapshot.searched && snapshot.entries === entries && snapshot.group == group && snapshot.tag == tag
    return when {
        current -> Found(snapshot.found, searched = true, current = true)
        snapshot.searched && snapshot.group == group && snapshot.tag == tag -> Found(ordered(narrowed, snapshot.found.map { it.id }), searched = true, current = false)
        else -> Found(narrowed, searched = false, current = false)
    }
}

private fun ordered(entries: List<Entry>, ids: List<String>): List<Entry> {
    val byId = entries.associateBy { it.id }
    return ids.mapNotNull { byId[it] }
}
