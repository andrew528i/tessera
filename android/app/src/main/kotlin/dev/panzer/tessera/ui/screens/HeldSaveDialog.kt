package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.data.LockedLogin
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
fun HeldSaveDialog(draft: LockedLogin, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var busy by remember(draft.record) { mutableStateOf(false) }
    var error by remember(draft.record) { mutableStateOf<String?>(null) }

    fun decide(keep: Boolean) {
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { if (keep) onMessage(TesseraAutofillService.savedMessage(context, vault.keepHeld(draft))) else vault.discardHeld(draft) }
                .onFailure { error = describe(context, it) }
            busy = false
        }
    }

    AlertDialog(
        onDismissRequest = {},
        modifier = Modifier.veiled().testTag("heldSave"),
        containerColor = Palette.surface,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.held_question, draft.title), color = Palette.text)
                error?.let { Text(it, color = Palette.danger) }
            }
        },
        confirmButton = {
            TextButton(onClick = { decide(keep = true) }, enabled = !busy, modifier = Modifier.testTag("heldKeep")) {
                Text(stringResource(R.string.held_keep), color = Palette.accent)
            }
        },
        dismissButton = {
            TextButton(onClick = { decide(keep = false) }, enabled = !busy, modifier = Modifier.testTag("heldDiscard")) {
                Text(stringResource(R.string.held_discard), color = Palette.muted)
            }
        },
    )
}
