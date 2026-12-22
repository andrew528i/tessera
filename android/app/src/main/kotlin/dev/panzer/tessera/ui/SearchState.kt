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

private class SearchSnapshot(val entries: List<Entry>, val group: GroupFilter, val tag: Tag?, val found: List<Entry>)

@Composable
fun rememberSearch(
    vault: Vault,
    entries: List<Entry>,
    query: String,
    group: GroupFilter = GroupFilter.All,
    tag: Tag? = null,
    label: (Tag) -> String? = { null },
    onError: (Throwable) -> Unit = {},
): List<Entry> {
    val narrowed = remember(entries, group, tag) { Search.narrow(entries, group, tag) }
    var snapshot by remember { mutableStateOf(SearchSnapshot(entries, group, tag, narrowed)) }
    val currentLabel by rememberUpdatedState(label)
    val currentError by rememberUpdatedState(onError)
    LaunchedEffect(vault, entries, query, group, tag) {
        if (query.isNotBlank()) delay(SEARCH_DEBOUNCE_MILLIS)
        try {
            val found = Search.filter(vault, entries, query, group, tag, label = { currentLabel(it) })
            snapshot = SearchSnapshot(entries, group, tag, found)
        } catch (_: TesseraException.Locked) {
        } catch (_: TesseraException.Rekeyed) {
        } catch (error: Throwable) {
            currentError(error)
        }
    }
    return if (snapshot.entries === entries && snapshot.group == group && snapshot.tag == tag) snapshot.found else narrowed
}
