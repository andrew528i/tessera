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
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
fun RecoveryDialog(onDone: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val throttle = rememberThrottle()
    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.recovery_title), color = Palette.text) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(
                        stringResource(R.string.recovery_text),
                        color = Palette.muted,
                    )
                    TesseraTextField(password, { password = it; passwordTouched = true }, stringResource(R.string.recovery_password), secret = true, tag = "recoveryPassword")
                    val shown = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else error
                    shown?.let { Text(it, color = Palette.danger) }
                    DisabledReason(stringResource(R.string.reason_master_password), tag = "recoverReason", show = password.isEmpty() && passwordTouched)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !busy && password.isNotEmpty() && !throttle.active,
                    onClick = {
                        busy = true
                        error = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.recover(password) }
                                .onSuccess {
                                    onMessage(resources.getQuantityString(R.plurals.recovery_recovered, it, it))
                                    onDone()
                                }
                                .onFailure { if (!throttle.adopt(it)) error = describe(context, it) }
                            busy = false
                        }
                    },
                    modifier = Modifier.testTag("recover"),
                ) { Text(stringResource(R.string.recovery_recover), color = Palette.accent) }
            },
            dismissButton = { TextButton(onClick = onDone, enabled = !busy) { Text(stringResource(R.string.recovery_later), color = Palette.muted) } },
        )
    }
}
