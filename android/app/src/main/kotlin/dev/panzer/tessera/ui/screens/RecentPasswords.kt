package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.data.GeneratedPassword
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.delay

@Composable
internal fun RecentPasswordsSection(
    items: List<GeneratedPassword>,
    onUse: ((GeneratedPassword) -> Unit)?,
    onCopy: (GeneratedPassword) -> Unit,
    modifier: Modifier = Modifier,
    limit: Int = 0,
    onAll: (() -> Unit)? = null,
) {
    val shown = if (limit > 0) items.take(limit) else items
    if (items.isEmpty()) return
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SectionLabel(stringResource(R.string.generated_title), Modifier.testTag("recentSectionHeading"))
        shown.forEach { item ->
            Panel(Modifier.testTag("recent:${item.id}")) {
                RecentPasswordBody(item, onUse, onCopy)
            }
        }
        if (onAll != null && items.size > shown.size) {
            QuietButton(stringResource(R.string.recent_passwords_all), onClick = onAll, tag = "recentAll", flush = true)
        }
    }
}

@Composable
internal fun RecentPasswordBody(
    item: GeneratedPassword,
    onUse: ((GeneratedPassword) -> Unit)?,
    onCopy: (GeneratedPassword) -> Unit,
) {
    val context = LocalContext.current
    val now = rememberNow()
    var shown by remember(item.id) { mutableStateOf(false) }
    var copied by remember(item.id) { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1600)
            copied = false
        }
    }
    val title = recentTitle(item)
    val useLabel = stringResource(R.string.recent_passwords_use_named, title)
    val place = item.domain ?: item.packageName ?: stringResource(R.string.generated_made_on_computer).takeIf { item.place != null } ?: stringResource(R.string.generated_unknown_app)
    Column(Modifier.padding(start = 14.dp, end = 6.dp, top = 10.dp, bottom = 2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Avatar(title, size = 34.dp, websites = listOfNotNull(item.domain))
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    listOfNotNull(item.username, place, ago(context, item.created, now)).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (shown) item.password else "•".repeat(12),
                fontFamily = Mono,
                style = MaterialTheme.typography.bodyLarge,
                color = Palette.text,
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            IconAction(
                if (shown) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                stringResource(if (shown) R.string.recent_passwords_hide_named else R.string.recent_passwords_show_named, title),
                { shown = !shown },
                tint = Palette.muted,
                tag = "recentShow:${item.id}",
            )
            IconAction(
                if (copied) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                if (copied) stringResource(R.string.generated_copied) else stringResource(R.string.recent_passwords_copy_named, title),
                {
                    copied = true
                    onCopy(item)
                },
                tint = if (copied) Palette.accent else Palette.muted,
                tag = "recentCopy:${item.id}",
            )
            if (onUse != null) {
                QuietButton(
                    stringResource(R.string.recent_passwords_use),
                    onClick = { onUse(item) },
                    tag = "recentUse:${item.id}",
                    modifier = Modifier.semantics { contentDescription = useLabel },
                )
            }
        }
    }
}

@Composable
internal fun RecentPasswordsList(
    items: List<GeneratedPassword>,
    onUse: ((GeneratedPassword) -> Unit)?,
    onCopy: (GeneratedPassword) -> Unit,
) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SectionLabel(stringResource(R.string.generated_title), Modifier.testTag("recentHeading"))
        if (items.isEmpty()) {
            Text(
                stringResource(R.string.recent_passwords_empty),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
                modifier = Modifier.testTag("recentEmpty"),
            )
        } else {
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                items(items, key = { it.id }) { item ->
                    Panel(Modifier.testTag("recent:${item.id}")) {
                        RecentPasswordBody(item, onUse, onCopy)
                    }
                }
            }
        }
    }
}

@Composable
internal fun recentTitle(item: GeneratedPassword): String {
    val context = LocalContext.current
    return placeOf(context, item)
}
