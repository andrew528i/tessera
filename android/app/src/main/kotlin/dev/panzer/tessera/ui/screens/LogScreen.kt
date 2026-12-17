package dev.panzer.tessera.ui.screens

import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import dev.panzer.tessera.R
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.theme.Palette
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.JournalRecord

private const val FOLDED_LINES = 3

@Composable
fun LogScreen(onBack: () -> Unit) {
    var records by remember { mutableStateOf<List<JournalRecord>?>(null) }
    var area by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { records = withContext(Dispatchers.IO) { Diagnostics.records() } }
    val areas = remember(records) { records.orEmpty().map { it.area }.distinct().sorted() }
    val shown = remember(records, area) { records.orEmpty().filter { area == null || it.area == area } }
    val time = remember { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.MEDIUM) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val share = stringResource(R.string.log_share)

    LazyColumn(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().testTag("log"), contentPadding = PaddingValues(bottom = 32.dp)) {
        item {
            Header(stringResource(R.string.log_title), onBack) {
                if (!records.isNullOrEmpty()) {
                    IconAction(Icons.Rounded.Share, share, {
                        scope.launch {
                            val file = withContext(Dispatchers.IO) { Diagnostics.export(File(context.cacheDir, "shared")) }
                            val send = Intent(Intent.ACTION_SEND)
                                .setType("text/plain")
                                .putExtra(Intent.EXTRA_STREAM, FileProvider.getUriForFile(context, "${context.packageName}.files", file))
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            context.startActivity(Intent.createChooser(send, share))
                        }
                    }, tag = "logShare")
                }
            }
        }
        item {
            Text(
                stringResource(R.string.log_intro),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
            )
        }
        if (areas.size > 1) {
            item {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Pill(stringResource(R.string.log_all), area == null, { area = null }, tag = "logArea:all")
                    areas.forEach { name -> Pill(name, area == name, { area = name }, tag = "logArea:$name") }
                }
            }
        }
        if (records != null && shown.isEmpty()) {
            item {
                Text(
                    stringResource(R.string.log_empty),
                    color = Palette.muted,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp).testTag("logEmpty"),
                )
            }
        }
        itemsIndexed(shown) { index, record ->
            if (index > 0) Divider()
            Record(record, time.format(Date(record.millis.toLong())))
        }
    }
}

@Composable
private fun Record(record: JournalRecord, time: String) {
    var open by remember(record) { mutableStateOf(false) }
    Column(
        Modifier
            .fillMaxWidth()
            .clickable { open = !open }
            .padding(horizontal = 20.dp, vertical = 10.dp)
            .testTag("logRecord"),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(record.area, style = MaterialTheme.typography.labelMedium, color = Palette.accent)
            Text(time, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        }
        Text(
            record.message,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.text,
            maxLines = if (open) Int.MAX_VALUE else FOLDED_LINES,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 2.dp),
        )
    }
}
