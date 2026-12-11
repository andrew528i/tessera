package dev.panzer.tessera.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Websites
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Style

private data class CustomField(val name: String, val value: String, val protected: Boolean)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditScreen(id: String?, newKind: Kind, onDone: (String) -> Unit, onCancel: () -> Unit, generatedId: String? = null) {
    val app = TesseraApplication.of(LocalContext.current)
    val vault = app.vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var kind by remember { mutableStateOf(newKind) }
    var title by remember { mutableStateOf("") }
    val values = remember { mutableStateMapOf<String, String>() }
    val original = remember { mutableStateMapOf<String, String>() }
    val custom = remember { mutableStateListOf<CustomField>() }
    val originalCustom = remember { mutableStateListOf<String>() }
    var group by remember { mutableStateOf<String?>(null) }
    var loaded by remember { mutableStateOf(id == null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var generating by remember { mutableStateOf(false) }
    var newGroup by remember { mutableStateOf<String?>(null) }
    var newField by remember { mutableStateOf(false) }

    LaunchedEffect(generatedId) {
        if (id != null || generatedId == null) return@LaunchedEffect
        val item = withContext(Dispatchers.IO) { app.generated.load() }.firstOrNull { it.id == generatedId } ?: return@LaunchedEffect
        val target = Target(item.domain, item.packageName)
        title = Matcher.title(target)
        values[PASSWORD] = item.password
        values[URLS] = Matcher.url(target)
    }

    LaunchedEffect(id) {
        if (id == null) return@LaunchedEffect
        runCatching { vault.item(id) }.onSuccess { item ->
            kind = item.entry.kind
            group = item.entry.groupId
            item.fields.forEach { field ->
                when {
                    field.name.startsWith(PASSKEY) -> return@forEach
                    field.name == TITLE -> title = field.value
                    kindFields.getValue(item.entry.kind).any { it.name == field.name } -> values[field.name] = field.value
                    else -> custom += CustomField(field.name.removePrefix(CUSTOM), field.value, field.protected)
                }
                original[field.name] = field.value
            }
            originalCustom += item.fields.map { it.name }
                .filter { name -> name != TITLE && !name.startsWith(PASSKEY) && kindFields.getValue(item.entry.kind).none { it.name == name } }
            loaded = true
        }.onFailure { error = describe(it) }
    }

    fun save() {
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val specs = kindFields.getValue(kind)
                val fields = buildList {
                    add(FieldValue(TITLE, title.trim().ifEmpty { "Untitled" }, false))
                    specs.forEach { spec ->
                        val value = when {
                            spec.name == URLS -> Websites.normalize(values[spec.name])
                            spec.multiline -> values[spec.name].orEmpty().trimEnd()
                            else -> values[spec.name].orEmpty().trim()
                        }
                        if (value.isNotEmpty() || original.containsKey(spec.name)) add(FieldValue(spec.name, value.ifEmpty { null }, spec.secret))
                    }
                    val kept = custom.map { CUSTOM + it.name.trim() }.toSet()
                    custom.filter { it.name.isNotBlank() }.forEach { add(FieldValue(CUSTOM + it.name.trim(), it.value.ifEmpty { null }, it.protected)) }
                    originalCustom.filter { it !in kept }.forEach { add(FieldValue(it, null, false)) }
                }
                if (id == null) vault.create(kind, fields, group) else {
                    vault.update(id, fields, group)
                    id
                }
            }.onSuccess { saved ->
                if (generatedId != null) withContext(Dispatchers.IO) { app.generated.remove(generatedId) }
                onDone(saved)
            }.onFailure { error = describe(it) }
            busy = false
        }
    }

    if (!loaded) return

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(bottom = 32.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Cancel", onCancel, tag = "cancel")
            Text(
                if (id == null) "New ${kindNames.getValue(kind).lowercase()}" else "Edit",
                style = MaterialTheme.typography.titleLarge,
                color = Palette.text,
                modifier = Modifier.weight(1f),
            )
            if (busy) {
                CircularProgressIndicator(modifier = Modifier.padding(end = 20.dp).size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
            } else {
                QuietButton("Save", onClick = { save() }, tag = "save")
            }
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            TesseraTextField(value = title, onValueChange = { title = it }, label = "Title", capitalize = true, tag = "edit:title")
            kindFields.getValue(kind).forEach { spec ->
                if (spec.name == URLS) {
                    WebsitesField(values[URLS]) { values[URLS] = it }
                    return@forEach
                }
                TesseraTextField(
                    value = values[spec.name].orEmpty(),
                    onValueChange = { values[spec.name] = it },
                    label = spec.label,
                    secret = spec.secret && !spec.multiline,
                    singleLine = !spec.multiline,
                    monospace = spec.monospace,
                    keyboardType = spec.keyboard,
                    tag = "edit:${spec.name}",
                    trailing = if (spec.name == PASSWORD) {
                        { IconAction(Icons.Rounded.AutoAwesome, "Generate", onClick = { generating = true }, tint = Palette.accent, tag = "generate") }
                    } else {
                        null
                    },
                )
            }
            custom.forEachIndexed { index, field ->
                TesseraTextField(
                    value = field.value,
                    onValueChange = { custom[index] = field.copy(value = it) },
                    label = field.name,
                    secret = field.protected,
                    trailing = { IconAction(Icons.Rounded.Close, "Remove ${field.name}", onClick = { custom.removeAt(index) }, tint = Palette.muted) },
                )
            }
            QuietButton("Add a field", onClick = { newField = true }, tag = "addField")
            Column {
                SectionLabel("Group")
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    item { Pill("General", group == null, { group = null }, tag = "pick:none") }
                    items(groups, key = { it.id }) { option -> Pill(option.name, group == option.id, { group = option.id }, tag = "pick:${option.name}") }
                    item { Pill("+ New group", false, { newGroup = "" }, tag = "pick:new") }
                }
            }
            error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("editError")) }
        }
    }

    if (generating) {
        Generator(onUse = {
            values[PASSWORD] = it
            generating = false
        }, onDismiss = { generating = false })
    }

    newGroup?.let { name ->
        AlertDialog(
            onDismissRequest = { newGroup = null },
            containerColor = Palette.surface,
            title = { Text("New group") },
            text = { TesseraTextField(value = name, onValueChange = { newGroup = it }, label = "Name", capitalize = true, imeAction = ImeAction.Done, tag = "groupName") },
            confirmButton = {
                TextButton(onClick = {
                    val chosen = name.trim()
                    newGroup = null
                    scope.launch(Dispatchers.Main.immediate) { runCatching { vault.createGroup(chosen) }.onSuccess { group = it }.onFailure { error = describe(it) } }
                }, enabled = name.isNotBlank(), modifier = Modifier.testTag("createGroup")) { Text("Create") }
            },
            dismissButton = { TextButton(onClick = { newGroup = null }) { Text("Cancel") } },
        )
    }

    if (newField) {
        var name by remember { mutableStateOf("") }
        var hidden by remember { mutableStateOf(false) }
        AlertDialog(
            onDismissRequest = { newField = false },
            containerColor = Palette.surface,
            title = { Text("New field") },
            text = {
                Column {
                    TesseraTextField(value = name, onValueChange = { name = it }, label = "Name", capitalize = true, imeAction = ImeAction.Done, tag = "fieldName")
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = hidden, onCheckedChange = { hidden = it }, colors = CheckboxDefaults.colors(checkedColor = Palette.accent))
                        Text("Hidden value", color = Palette.text)
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    custom += CustomField(name.trim(), "", hidden)
                    newField = false
                }, enabled = name.isNotBlank() && custom.none { it.name == name.trim() }) { Text("Add") }
            },
            dismissButton = { TextButton(onClick = { newField = false }) { Text("Cancel") } },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Generator(onUse: (String) -> Unit, onDismiss: () -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    var style by remember { mutableStateOf(Style.STRONG) }
    var length by remember { mutableStateOf(20f) }
    var password by remember { mutableStateOf("") }
    var nonce by remember { mutableStateOf(0) }
    val range = when (style) {
        Style.PIN -> 4f..12f
        else -> 8f..64f
    }
    LaunchedEffect(style, length.toInt(), nonce) {
        password = runCatching { vault.generate(style, length.toInt().coerceIn(range.start.toInt(), range.endInclusive.toInt())) }.getOrDefault("")
    }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Palette.surface) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("Generate a password", style = MaterialTheme.typography.titleLarge, color = Palette.text)
            Text(
                password,
                fontFamily = Mono,
                fontSize = 22.sp,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.small)
                    .background(Palette.raised)
                    .padding(18.dp)
                    .testTag("generated"),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(Style.STRONG to "Strong", Style.LETTERS to "Letters", Style.SYMBOLS to "Symbols", Style.PIN to "PIN").forEach { (option, name) ->
                    Pill(name, style == option, {
                        style = option
                        length = if (option == Style.PIN) 6f else 20f
                    }, tag = "style:$name")
                }
            }
            if (style != Style.STRONG) {
                Text("Length ${length.toInt()}", color = Palette.muted, style = MaterialTheme.typography.labelMedium)
                Slider(
                    value = length.coerceIn(range),
                    onValueChange = { length = it },
                    valueRange = range,
                    colors = SliderDefaults.colors(thumbColor = Palette.accent, activeTrackColor = Palette.accent, inactiveTrackColor = Palette.outline),
                )
            } else {
                Text("Easy to type, 20 characters, like Apple's strong passwords", color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                QuietButton("Another one", onClick = { nonce++ }, tag = "regenerate")
                Spacer(Modifier.weight(1f))
            }
            Spacer(Modifier.height(4.dp))
            PrimaryButton(text = "Use this password", onClick = { onUse(password) }, enabled = password.isNotEmpty(), tag = "usePassword")
        }
    }
}

@Composable
private fun WebsitesField(text: String?, onChange: (String) -> Unit) {
    val rows = Websites.lines(text)
    val newest = remember { FocusRequester() }
    var added by remember { mutableStateOf(false) }
    fun replaced(change: (MutableList<String>) -> Unit) = onChange(rows.toMutableList().also(change).joinToString("\n"))
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        rows.forEachIndexed { index, row ->
            TesseraTextField(
                value = row,
                onValueChange = { value -> replaced { it[index] = value.replace("\n", "").trimStart() } },
                label = if (index == 0) "Websites" else "",
                keyboardType = KeyboardType.Uri,
                tag = "edit:urls:$index",
                focusRequester = if (index == rows.lastIndex) newest else null,
                trailing = if (rows.size > 1 || row.isNotEmpty()) {
                    { IconAction(Icons.Rounded.Close, "Remove website", onClick = { replaced { it.removeAt(index) } }, tint = Palette.muted, tag = "removeWebsite:$index") }
                } else {
                    null
                },
            )
        }
        QuietButton(
            "Add a website",
            onClick = {
                onChange(rows.joinToString("\n") + "\n")
                added = true
            },
            tag = "addWebsite",
        )
    }
    LaunchedEffect(rows.size) {
        if (added) {
            newest.requestFocus()
            added = false
        }
    }
}
