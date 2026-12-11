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
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
fun RecoveryDialog(onDone: () -> Unit, onMessage: (String) -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text("Recover changes", color = Palette.text) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(
                        "The master password was changed on two devices at the same moment. Some changes on this phone were saved under the other password. Enter it once to bring them back.",
                        color = Palette.muted,
                    )
                    TesseraTextField(password, { password = it }, "The other master password", secret = true, tag = "recoveryPassword")
                    error?.let { Text(it, color = Palette.danger) }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !busy && password.isNotEmpty(),
                    onClick = {
                        busy = true
                        error = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.recover(password) }
                                .onSuccess {
                                    onMessage("Recovered $it ${if (it == 1) "entry" else "entries"}")
                                    onDone()
                                }
                                .onFailure { error = describe(it) }
                            busy = false
                        }
                    },
                    modifier = Modifier.testTag("recover"),
                ) { Text("Recover", color = Palette.accent) }
            },
            dismissButton = { TextButton(onClick = onDone, enabled = !busy) { Text("Later", color = Palette.muted) } },
        )
    }
}
