package dev.panzer.tessera.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.ui.theme.Palette
import uniffi.tessera.Tag

@Composable
fun SelectableRow(
    title: String,
    detail: String?,
    websites: List<String>,
    checked: Boolean,
    onToggle: () -> Unit,
    tag: String,
    modifier: Modifier = Modifier,
    selectable: Boolean = true,
    onHold: (() -> Unit)? = null,
    tags: List<Tag> = emptyList(),
    badge: (@Composable () -> Unit)? = null,
    note: (@Composable () -> Unit)? = null,
    footer: (@Composable () -> Unit)? = null,
) {
    val tint by animateColorAsState(if (selectable && checked) Palette.accent.copy(alpha = 0.12f) else Color.Transparent, label = "rowSelection")
    Column(
        modifier
            .fillMaxWidth()
            .background(tint)
            .let {
                if (!selectable) {
                    it
                } else if (onHold != null) {
                    it.combinedClickable(role = Role.Checkbox, onLongClick = onHold, onClick = onToggle)
                        .semantics { toggleableState = ToggleableState(checked) }
                } else {
                    it.toggleable(value = checked, role = Role.Checkbox, onValueChange = { onToggle() })
                }
            }
            .padding(horizontal = 20.dp, vertical = 10.dp)
            .testTag(tag),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Avatar(title, websites = websites)
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                EntryLines(title, tags, detail)
                note?.invoke()
            }
            badge?.invoke()
            if (selectable) {
                Spacer(Modifier.width(12.dp))
                SelectionMark(checked)
            }
        }
        footer?.invoke()
    }
}
