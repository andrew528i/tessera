package dev.panzer.tessera.quick

import android.content.Context
import android.content.Intent
import android.view.HapticFeedbackConstants
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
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
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.SheetActivity
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.CopyButton
import dev.panzer.tessera.ui.components.Countdown
import dev.panzer.tessera.ui.components.EntryChoice
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.quickFields
import dev.panzer.tessera.ui.rememberSearch
import dev.panzer.tessera.ui.spacedCode
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.delay
import uniffi.tessera.Code
import uniffi.tessera.ItemDetails

class QuickActivity : SheetActivity() {
    override val heading: String = "Tessera"

    override val showsVault: Boolean = true

    private var chosen by mutableStateOf<String?>(null)
    private var copied by mutableStateOf<String?>(null)
    private var query by mutableStateOf("")

    override fun proceed() {
        step = Step.Content
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) TesseraApplication.of(this).left()
    }

    @Composable
    override fun Content() {
        val id = chosen
        BackHandler(enabled = id != null) {
            copied = null
            chosen = null
        }
        Column(Modifier.heightIn(max = 600.dp)) {
            AnimatedContent(id, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "quick") { shown ->
                Column {
                    if (shown == null) Finder() else Details(shown)
                }
            }
            copied?.let {
                Text(
                    it,
                    color = Palette.muted,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp).semantics { liveRegion = LiveRegionMode.Polite }.testTag("quickCopied"),
                )
            }
        }
    }

    @Composable
    private fun Finder() {
        val vault = TesseraApplication.of(this).vault
        val entries by vault.entries.collectAsStateWithLifecycle()
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        val found = rememberSearch(
            vault,
            entries.filter { quickFields(it.kind).isNotEmpty() || it.hasTotp },
            query,
            GroupFilter.All,
            label = { Tags.label(this, it) },
            onError = { Toast.makeText(this@QuickActivity, describe(this@QuickActivity, it), Toast.LENGTH_SHORT).show() },
        )
        TesseraTextField(
            query,
            { query = it },
            stringResource(R.string.quick_search),
            modifier = Modifier.padding(horizontal = 20.dp),
            imeAction = ImeAction.Search,
            onDone = {
                found.firstOrNull()?.let {
                    copied = null
                    chosen = it.id
                }
            },
            tag = "quickSearch",
            focusRequester = focus,
        )
        if (found.isEmpty()) {
            Text(
                if (entries.isEmpty()) stringResource(R.string.quick_empty_vault) else stringResource(R.string.quick_no_matches),
                color = Palette.muted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 20.dp).testTag("quickEmpty"),
            )
        }
        LazyColumn(Modifier.padding(top = 8.dp).padding(bottom = 16.dp)) {
            items(found, key = { it.id }) { entry ->
                EntryChoice(entry, tag = "quick:${entry.title}") {
                    copied = null
                    chosen = entry.id
                }
            }
        }
    }

    @Composable
    private fun Details(id: String) {
        val vault = TesseraApplication.of(this).vault
        val view = LocalView.current
        var item by remember(id) { mutableStateOf<ItemDetails?>(null) }
        var code by remember(id) { mutableStateOf<Code?>(null) }
        LaunchedEffect(id) {
            runCatching {
                val loaded = vault.item(id)
                val fresh = if (loaded.entry.hasTotp) runCatching { vault.totp(id) } else null
                loaded to fresh
            }.onSuccess { (loaded, fresh) ->
                code = fresh?.getOrNull()
                item = loaded
            }.onFailure {
                copied = describe(this@QuickActivity, it)
                chosen = null
            }
        }
        val lifecycle = LocalLifecycleOwner.current.lifecycle
        LaunchedEffect(item?.entry?.hasTotp) {
            if (item?.entry?.hasTotp != true) return@LaunchedEffect
            lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (true) {
                    delay(1000)
                    code = runCatching { vault.totp(id) }.getOrNull()
                }
            }
        }
        val details = item ?: return

        fun copy(label: String, value: String, sensitive: Boolean) {
            view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
            Clipboard.copy(this, value, sensitive)
            vault.markUsed(id)
            copied = getString(R.string.copied, label)
        }

        Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.quick_back), {
                copied = null
                chosen = null
            }, tag = "quickBack")
            Avatar(details.entry.title, size = 38.dp, websites = details.entry.urls)
            Spacer(Modifier.width(12.dp))
            Text(details.entry.title, style = MaterialTheme.typography.titleLarge, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            IconAction(Icons.AutoMirrored.Rounded.OpenInNew, stringResource(R.string.quick_open), {
                TesseraApplication.of(this@QuickActivity).expectingReturn = true
                TesseraApplication.of(this@QuickActivity).choose(id)
                startActivity(Intent(this@QuickActivity, MainActivity::class.java).setAction(MainActivity.OPEN_CHOSEN))
                finish()
            }, tint = Palette.accent, tag = "quickOpen")
        }
        Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val values = details.fields.associate { it.name to it.value }
            val copyable = quickFields(details.entry.kind, details.entry.tags).filter { !values[it.name].isNullOrEmpty() }
            if (copyable.isEmpty() && code == null) {
                Text(
                    stringResource(R.string.quick_nothing_to_copy),
                    color = Palette.muted,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp).testTag("quickNothing"),
                )
            }
            copyable.forEach { spec ->
                val value = values.getValue(spec.name)
                val label = stringResource(spec.label)
                QuickRow(label, if (spec.secret) "•".repeat(10) else value, spec.monospace, "quickCopy:${spec.name}") {
                    copy(label, value, spec.secret)
                }
            }
            code?.let { current ->
                val label = stringResource(R.string.quick_one_time_code)
                QuickRow(label, spacedCode(current.code), true, "quickCode", trailing = {
                    Countdown(current.remaining.toLong(), current.period.toLong())
                }) { copy(label, current.code, true) }
            }
        }
    }

    @Composable
    private fun QuickRow(label: String, shown: String, monospace: Boolean, tag: String, trailing: @Composable (() -> Unit)? = null, onCopy: () -> Unit) {
        Row(Modifier.fillMaxWidth().clickable(onClick = onCopy).padding(start = 20.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(label, color = Palette.muted, style = MaterialTheme.typography.labelMedium)
                Text(
                    shown,
                    color = Palette.text,
                    style = MaterialTheme.typography.bodyLarge,
                    fontFamily = if (monospace) Mono else null,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            trailing?.invoke()
            CopyButton(stringResource(R.string.quick_copy, label), onCopy, tag = tag)
        }
    }

    companion object {
        fun intent(context: Context): Intent = Intent(context, QuickActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
    }
}
