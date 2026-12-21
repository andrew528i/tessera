package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.GeneratedPassword
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
fun GeneratedScreen(onBack: () -> Unit, onSave: (GeneratedPassword) -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val items by app.generated.items.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) { runCatching { app.vault.reload() }.onFailure { onMessage(describe(context, it)) } }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.generated_back), onBack, tag = "back")
            Text(stringResource(R.string.generated_title), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Text(
            stringResource(R.string.generated_intro),
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
        if (items.isEmpty()) {
            Text(
                stringResource(R.string.generated_empty),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.faint,
                modifier = Modifier.padding(20.dp).testTag("generatedEmpty"),
            )
        }
        LazyColumn(
            contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(items, key = { it.id }) { item ->
                GeneratedRow(
                    item = item,
                    onCopy = {
                        Clipboard.copy(context, item.password, sensitive = true)
                        onMessage(resources.getString(R.string.generated_copied))
                    },
                    onSave = { onSave(item) },
                    onDelete = {
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { app.vault.forgetGenerated(item.id) }
                                .onSuccess {
                                    onUndoable(resources.getString(R.string.generated_deleted, placeOf(context, item))) {
                                        app.vault.keepGenerated(item.password, item.domain, item.packageName, item.username)
                                    }
                                }
                                .onFailure { onMessage(describe(context, it)) }
                        }
                    },
                )
            }
        }
    }
}

@Composable
private fun GeneratedRow(item: GeneratedPassword, onCopy: () -> Unit, onSave: () -> Unit, onDelete: () -> Unit) {
    var shown by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val now = rememberNow()
    val title = placeOf(context, item)
    val place = item.domain ?: item.packageName ?: stringResource(R.string.generated_made_on_computer).takeIf { item.place != null } ?: stringResource(R.string.generated_unknown_app)
    Panel(Modifier.testTag("generated:$title")) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 14.dp, bottom = 6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Avatar(title, size = 38.dp, websites = listOfNotNull(item.domain))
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
                IconAction(Icons.Rounded.Delete, stringResource(R.string.generated_delete), onDelete, tint = Palette.muted, tag = "deleteGenerated:$title")
            }
            Row(Modifier.padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    if (shown) item.password else "•".repeat(12),
                    fontFamily = Mono,
                    style = MaterialTheme.typography.bodyLarge,
                    color = Palette.text,
                    modifier = Modifier.weight(1f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                IconAction(if (shown) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility, if (shown) stringResource(R.string.generated_hide) else stringResource(R.string.generated_show), { shown = !shown }, tint = Palette.muted)
                IconAction(Icons.Rounded.ContentCopy, stringResource(R.string.generated_copy), onCopy, tint = Palette.muted, tag = "copyGenerated:$title")
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                QuietButton(stringResource(R.string.generated_save_as_login), onClick = onSave, tag = "saveGenerated:$title")
            }
        }
    }
}

internal fun placeOf(context: android.content.Context, item: GeneratedPassword): String =
    if (item.domain == null && item.packageName == null && item.place != null) item.place else Matcher.title(context, Target(item.domain, item.packageName))