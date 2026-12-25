package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.theme.Palette

enum class NextStep(val icon: ImageVector, val title: Int, val text: Int) {
    Autofill(Icons.Rounded.Key, R.string.steps_fill_title, R.string.setup_autofill_text),
    Biometric(Icons.Rounded.Fingerprint, R.string.settings_biometric, R.string.setup_biometric_text),
    Device(Icons.Rounded.Devices, R.string.devices_add, R.string.steps_device_text),
    Import(Icons.Rounded.SwapHoriz, R.string.bring_title, R.string.steps_import_text),
}

@Composable
fun rememberNextSteps(empty: Boolean): List<NextStep>? {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val stored by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    val grants = rememberGrants(context)
    val alone by produceState<Boolean?>(null) { value = runCatching { app.vault.devices().size == 1 }.getOrDefault(false) }
    val settings = stored ?: return null
    if (settings.setupSeen >= SETUP_VERSION || app.vault.isHidden()) return emptyList()
    val single = alone ?: return null
    return listOfNotNull(
        NextStep.Autofill.takeIf { !grants.service },
        NextStep.Biometric.takeIf { app.biometric.available && !(settings.biometric && app.biometric.enrolled) },
        NextStep.Device.takeIf { single },
        NextStep.Import.takeIf { empty },
    )
}

@Composable
fun NextSteps(steps: List<NextStep>, onStep: (NextStep) -> Unit, onHide: () -> Unit) {
    Panel(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 10.dp).testTag("nextSteps")) {
        Column {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.steps_title), style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.weight(1f).padding(vertical = 8.dp))
                QuietButton(stringResource(R.string.steps_hide), onClick = onHide, color = Palette.muted, tag = "nextStepsHide")
            }
            steps.forEachIndexed { index, step ->
                if (index > 0) Divider()
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable(role = Role.Button) { onStep(step) }
                        .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp)
                        .testTag("nextStep:${step.name}"),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(step.icon, contentDescription = null, tint = Palette.muted, modifier = Modifier.size(22.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(stringResource(step.title), style = MaterialTheme.typography.bodyLarge, color = Palette.text)
                        Text(stringResource(step.text), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                    }
                    Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = Palette.faint)
                }
            }
        }
    }
}
