package dev.panzer.tessera.ui.components

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.BrowserAutofill
import dev.panzer.tessera.data.BrowserAutofillState
import dev.panzer.tessera.data.BrowserAutofillStatus
import dev.panzer.tessera.data.SourceLogos
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun rememberBrowserStatuses(context: Context, active: Boolean): List<BrowserAutofillStatus> {
    var revision by remember { mutableIntStateOf(0) }
    val lifecycle = LocalLifecycleOwner.current
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) revision++ }
        lifecycle.lifecycle.addObserver(observer)
        onDispose { lifecycle.lifecycle.removeObserver(observer) }
    }
    val statuses by produceState(initialValue = emptyList<BrowserAutofillStatus>(), active, revision) {
        value = if (active) withContext(Dispatchers.IO) { BrowserAutofill.statuses(context) } else emptyList()
    }
    return statuses
}

@Composable
fun BrowserHint(status: BrowserAutofillStatus, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val intent = remember(status.packageName, status.state) { BrowserAutofill.settingsIntent(context, status) }
    val logo = SourceLogos.icon(status.id)
    Panel(modifier.testTag("browserHint")) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 16.dp, bottom = 8.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                if (logo != null) {
                    Tile(status.name, null, 36.dp, logo = true, painter = painterResource(logo), modifier = Modifier.testTag("browserHintLogo"))
                } else {
                    StatusMark(Icons.Rounded.Key, Palette.muted)
                }
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(
                        stringResource(R.string.browser_hint_sentence, status.name),
                        style = MaterialTheme.typography.titleMedium,
                        color = Palette.text,
                        modifier = Modifier.testTag("browserHintText"),
                    )
                    if (intent == null) {
                        Spacer(Modifier.height(4.dp))
                        Text(
                            stringResource(R.string.browser_hint_steps, status.name),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.muted,
                            modifier = Modifier.testTag("browserHintSteps"),
                        )
                    }
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                QuietButton(stringResource(R.string.browser_hint_hide), onClick = onDismiss, color = Palette.muted, tag = "browserHintDismiss")
                if (intent != null) {
                    QuietButton(
                        stringResource(R.string.browser_hint_open, status.name),
                        onClick = {
                            app.expectingReturn = true
                            context.startActivity(intent)
                        },
                        tag = "browserHintOpen",
                    )
                }
            }
        }
    }
}

@Composable
fun BrowserStateRow(status: BrowserAutofillStatus, onClick: (() -> Unit)?, tag: String = "browserState") {
    val logo = SourceLogos.icon(status.id)
    Row(
        Modifier
            .fillMaxWidth()
            .let { if (onClick != null) it.clickable(onClick = onClick) else it }
            .padding(start = 16.dp, end = 8.dp, top = 14.dp, bottom = 14.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (logo != null) {
            Tile(status.name, null, 40.dp, logo = true, painter = painterResource(logo))
        } else {
            StatusMark(Icons.Rounded.Key, Palette.muted)
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f).padding(end = 8.dp)) {
            Text(stringResource(R.string.browser_hint_row_title, status.name), style = MaterialTheme.typography.titleMedium, color = Palette.text)
            Spacer(Modifier.height(2.dp))
            Text(
                stringResource(if (status.state == BrowserAutofillState.Off) R.string.browser_hint_state_off else R.string.browser_hint_sentence, status.name),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
            )
        }
        if (onClick != null) {
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = Palette.faint, modifier = Modifier.padding(end = 8.dp))
        }
    }
}
