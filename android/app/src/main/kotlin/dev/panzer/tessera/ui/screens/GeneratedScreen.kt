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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.GeneratedPassword
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun GeneratedScreen(onBack: () -> Unit, onSave: (GeneratedPassword) -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val generated = TesseraApplication.of(context).generated
    val items by generated.items.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) { withContext(Dispatchers.IO) { generated.load() } }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onBack, tag = "back")
            Text("Generated passwords", style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Text(
            "Passwords Tessera created while you filled a form. They stay on this phone, encrypted, for 6 months or until you save them as a login.",
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
        if (items.isEmpty()) {
            Text(
                "Nothing here. Tap “Strong password” above the keyboard when you sign up somewhere.",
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
                        onMessage("Password copied")
                    },
                    onSave = { onSave(item) },
                    onDelete = {
                        scope.launch(Dispatchers.Main.immediate) {
                            withContext(Dispatchers.IO) { generated.remove(item.id) }
                            onUndoable("Password for ${Matcher.title(context, Target(item.domain, item.packageName))} deleted") {
                                withContext(Dispatchers.IO) { generated.restore(item) }
                            }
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
    val target = Target(item.domain, item.packageName)
    val title = Matcher.title(LocalContext.current, target)
    val place = item.domain ?: item.packageName ?: "Unknown app"
    Panel(Modifier.testTag("generated:$title")) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 14.dp, bottom = 6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Avatar(title, size = 38.dp, website = item.domain)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        listOfNotNull(item.username, place, ago(item.created, System.currentTimeMillis())).joinToString(" · "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconAction(Icons.Rounded.Delete, "Delete", onDelete, tint = Palette.muted, tag = "deleteGenerated:$title")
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
                IconAction(if (shown) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility, if (shown) "Hide" else "Show", { shown = !shown }, tint = Palette.muted)
                IconAction(Icons.Rounded.ContentCopy, "Copy", onCopy, tint = Palette.muted, tag = "copyGenerated:$title")
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                QuietButton("Save as login", onClick = onSave, tag = "saveGenerated:$title")
            }
        }
    }
}
