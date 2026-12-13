package dev.panzer.tessera.ui.screens

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.net.Uri
import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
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
import androidx.compose.material.icons.rounded.QrCodeScanner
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
import androidx.compose.runtime.key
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Websites
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.fieldsOf
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Style
import uniffi.tessera.Tag

private data class CustomField(val name: String, val value: String, val protected: Boolean)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditScreen(
    id: String?,
    newKind: Kind,
    onDone: (String) -> Unit,
    onCancel: () -> Unit,
    onMessage: (String) -> Unit,
    generatedId: String? = null,
    newGroupId: String? = null,
) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var kind by remember { mutableStateOf(newKind) }
    var title by remember { mutableStateOf("") }
    val values = remember { mutableStateMapOf<String, String>() }
    val original = remember { mutableStateMapOf<String, String>() }
    val baseline = remember { mutableStateMapOf<String, String>() }
    var pendingGroup by remember { mutableStateOf<String?>(null) }
    var scanNote by remember { mutableStateOf<String?>(null) }
    var scanAttempt by remember { mutableStateOf(0) }
    var cameraBlocked by remember { mutableStateOf(false) }
    val custom = remember { mutableStateListOf<CustomField>() }
    val originalCustom = remember { mutableStateListOf<String>() }
    val originalFields = remember { mutableStateListOf<CustomField>() }
    var group by remember { mutableStateOf(newGroupId) }
    var originalGroup by remember { mutableStateOf(newGroupId) }
    var loaded by remember { mutableStateOf(id == null) }
    var busy by remember { mutableStateOf(false) }
    var generating by remember { mutableStateOf(false) }
    var newGroup by remember { mutableStateOf<String?>(null) }
    var newField by remember { mutableStateOf(false) }
    var discarding by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var tags by remember { mutableStateOf(emptyList<Tag>()) }
    val titleFocus = remember { FocusRequester() }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        when {
            granted -> scanning = true
            (context as? Activity)?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == false -> cameraBlocked = true
            else -> onMessage("Tessera needs the camera to scan the code")
        }
    }
    val dirty = title.trim() != baseline[TITLE].orEmpty() ||
        kindFields.getValue(kind).any { values[it.name].orEmpty().trim() != baseline[it.name].orEmpty().trim() } ||
        custom.toList() != originalFields.toList() ||
        group != originalGroup ||
        pendingGroup != null
    val empty = title.isBlank() && kindFields.getValue(kind).all { values[it.name].isNullOrBlank() } && custom.all { it.value.isBlank() }

    fun leave() {
        if (dirty) discarding = true else onCancel()
    }

    LaunchedEffect(generatedId) {
        if (id != null || generatedId == null) return@LaunchedEffect
        val item = withContext(Dispatchers.IO) { app.generated.load() }.firstOrNull { it.id == generatedId } ?: return@LaunchedEffect
        val target = Target(item.domain, item.packageName)
        title = Matcher.title(context, target)
        values[PASSWORD] = item.password
        values[URLS] = Matcher.url(target)
        item.username?.let { values[USERNAME] = it }
        baseline[TITLE] = title
        baseline[PASSWORD] = item.password
        baseline[URLS] = values[URLS].orEmpty()
        baseline[USERNAME] = values[USERNAME].orEmpty()
    }

    LaunchedEffect(id) {
        if (id == null) return@LaunchedEffect
        runCatching { vault.item(id) }.onSuccess { item ->
            kind = item.entry.kind
            tags = item.entry.tags
            group = item.entry.groupId
            originalGroup = item.entry.groupId
            item.fields.forEach { field ->
                when {
                    field.name.startsWith(PASSKEY) -> return@forEach
                    field.name == TITLE -> title = field.value
                    kindFields.getValue(item.entry.kind).any { it.name == field.name } -> values[field.name] = field.value
                    else -> custom += CustomField(field.name.removePrefix(CUSTOM), field.value, field.protected)
                }
                original[field.name] = field.value
            }
            originalFields += custom
            baseline.putAll(original)
            originalCustom += item.fields.map { it.name }
                .filter { name -> name != TITLE && !name.startsWith(PASSKEY) && kindFields.getValue(item.entry.kind).none { it.name == name } }
            loaded = true
        }.onFailure {
            onMessage(describe(it))
            onCancel()
        }
    }

    LaunchedEffect(loaded) {
        if (loaded && id == null && generatedId == null) titleFocus.requestFocus()
    }

    fun fallbackTitle(): String =
        Websites.lines(values[URLS]).firstNotNullOfOrNull { Search.site(it) }?.let { Matcher.title(Target(it, null)) }
            ?: values[USERNAME]?.trim()?.takeIf { it.isNotEmpty() }
            ?: kindNames.getValue(kind)

    fun save() {
        if (id != null && !dirty) {
            onCancel()
            return
        }
        if (id == null && empty) {
            onMessage("Add something first")
            return
        }
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                values[TOTP]?.trim()?.takeIf { it.isNotEmpty() }?.let { secret ->
                    runCatching { vault.checkTotp(secret) }.onFailure { throw IllegalArgumentException("The 2FA secret is not valid: ${describe(it)}") }
                }
                val specs = kindFields.getValue(kind)
                val fields = buildList {
                    add(FieldValue(TITLE, title.trim().ifEmpty { fallbackTitle() }, false))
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
                val target = pendingGroup?.let { name -> vault.createGroup(name).also { group = it; pendingGroup = null } } ?: group
                if (id == null) vault.create(kind, fields, target) else {
                    vault.update(id, fields, target)
                    id
                }
            }.onSuccess { saved ->
                if (generatedId != null) runCatching { app.vault.forgetGenerated(generatedId) }
                onDone(saved)
            }.onFailure { onMessage(describe(it)) }
            busy = false
        }
    }

    if (!loaded) return

    BackHandler { leave() }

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
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Cancel", { leave() }, tag = "cancel")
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
            TesseraTextField(value = title, onValueChange = { title = it }, label = "Title", capitalize = true, tag = "edit:title", focusRequester = titleFocus)
            fieldsOf(kind, tags).forEach { spec ->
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
                    trailing = when (spec.name) {
                        PASSWORD -> {
                            { IconAction(Icons.Rounded.AutoAwesome, "Generate", onClick = { generating = true }, tint = Palette.accent, tag = "generate") }
                        }
                        TOTP -> {
                            {
                                IconAction(Icons.Rounded.QrCodeScanner, "Scan the 2FA QR code", onClick = {
                                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) scanning = true
                                    else camera.launch(Manifest.permission.CAMERA)
                                }, tint = Palette.accent, tag = "scanTotp")
                            }
                        }
                        else -> null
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
                    item {
                        Pill("General", group == null && pendingGroup == null, {
                            group = null
                            pendingGroup = null
                        }, tag = "pick:none")
                    }
                    items(groups, key = { it.id }) { option ->
                        Pill(option.name, group == option.id, {
                            group = option.id
                            pendingGroup = null
                        }, tag = "pick:${option.name}")
                    }
                    pendingGroup?.let { name -> item { Pill("$name · new", true, {}, tag = "pick:pending") } }
                    item { Pill("+ New group", false, { newGroup = "" }, tag = "pick:new") }
                }
            }
        }
    }

    if (scanning) {
        Ungated {
            Dialog(onDismissRequest = { scanning = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
                Column(
                    Modifier.fillMaxWidth().padding(20.dp).veiled().clip(MaterialTheme.shapes.large).background(Palette.surface).padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text("Scan the 2FA QR code", style = MaterialTheme.typography.titleLarge, color = Palette.text)
                    Text(scanNote ?: "The site shows it when you turn on two-factor sign-in", color = if (scanNote != null) Palette.warning else Palette.muted, style = MaterialTheme.typography.bodyMedium)
                    key(scanAttempt) {
                        QrScanner(
                            onResult = { scanned ->
                                scope.launch(Dispatchers.Main.immediate) {
                                    if (runCatching { vault.checkTotp(scanned) }.isFailure) {
                                        scanNote = "That is not a 2FA code. Try the QR code from the site's two-factor settings."
                                        scanAttempt++
                                        return@launch
                                    }
                                    scanning = false
                                    scanNote = null
                                    values[TOTP] = scanned.trim()
                                    val (issuer, account) = otpauthLabel(scanned)
                                    if (title.isBlank() && issuer != null) title = issuer
                                    if (kind == Kind.LOGIN && values[USERNAME].isNullOrBlank() && account != null) values[USERNAME] = account
                                    onMessage("2FA secret added")
                                }
                            },
                            modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.medium),
                        )
                    }
                    QuietButton("Cancel", onClick = { scanning = false }, modifier = Modifier.align(Alignment.End))
                }
            }
        }
    }

    if (discarding) {
        Ungated {
            AlertDialog(
                onDismissRequest = { discarding = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("Discard changes?") },
                text = { Text(if (id == null) "This entry has not been saved yet." else "Your edits to this entry have not been saved.", color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        discarding = false
                        onCancel()
                    }, modifier = Modifier.testTag("discard")) { Text("Discard", color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { discarding = false }) { Text("Keep editing") } },
            )
        }
    }

    if (generating) {
        Generator(onUse = {
            values[PASSWORD] = it
            generating = false
        }, onDismiss = { generating = false })
    }

    fun createGroup(name: String) {
        val chosen = name.trim()
        newGroup = null
        val existing = groups.firstOrNull { it.name.equals(chosen, ignoreCase = true) }
        if (existing != null) {
            group = existing.id
            pendingGroup = null
        } else {
            pendingGroup = chosen
            group = null
        }
    }

    if (cameraBlocked) {
        Ungated {
            AlertDialog(
                onDismissRequest = { cameraBlocked = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("Camera is off for Tessera") },
                text = { Text("Android no longer asks for it. Open App info → Permissions → Camera and allow it there.", color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        cameraBlocked = false
                        Grants(context as FragmentActivity).appInfo()
                    }) { Text("Open App info") }
                },
                dismissButton = { TextButton(onClick = { cameraBlocked = false }) { Text("Not now") } },
            )
        }
    }

    newGroup?.let { name ->
        Ungated {
            AlertDialog(
                onDismissRequest = { newGroup = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("New group") },
                text = {
                    TesseraTextField(
                        value = name,
                        onValueChange = { newGroup = it },
                        label = "Name",
                        capitalize = true,
                        imeAction = ImeAction.Done,
                        onDone = { if (name.isNotBlank()) createGroup(name) },
                        tag = "groupName",
                    )
                },
                confirmButton = {
                    TextButton(onClick = { createGroup(name) }, enabled = name.isNotBlank(), modifier = Modifier.testTag("createGroup")) { Text("Create") }
                },
                dismissButton = { TextButton(onClick = { newGroup = null }) { Text("Cancel") } },
            )
        }
    }

    if (newField) {
        var name by remember { mutableStateOf("") }
        var hidden by remember { mutableStateOf(false) }
        Ungated {
            AlertDialog(
                onDismissRequest = { newField = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text("New field") },
                text = {
                    Column {
                        TesseraTextField(
                            value = name,
                            onValueChange = { name = it },
                            label = "Name",
                            capitalize = true,
                            imeAction = ImeAction.Done,
                            onDone = {
                                if (name.isNotBlank() && custom.none { it.name == name.trim() }) {
                                    custom += CustomField(name.trim(), "", hidden)
                                    newField = false
                                }
                            },
                            tag = "fieldName",
                        )
                        if (custom.any { it.name == name.trim() }) {
                            Text("This entry already has a field with that name", color = Palette.danger, style = MaterialTheme.typography.bodySmall)
                        }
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
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Generator(onUse: (String) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val scope = rememberCoroutineScope()
    var style by remember { mutableStateOf<Style?>(null) }
    var length by remember { mutableStateOf(20f) }
    var password by remember { mutableStateOf("") }
    var nonce by remember { mutableStateOf(0) }
    val lengths = remember { mutableStateMapOf<Style, Float>() }
    var copied by remember { mutableStateOf(false) }
    val view = LocalView.current
    LaunchedEffect(Unit) {
        val saved = app.settings.values.first()
        val chosen = Style.entries.firstOrNull { it.name == saved.generatorStyle } ?: Style.STRONG
        length = saved.generatorLength.takeIf { it > 0 }?.toFloat() ?: if (chosen == Style.PIN) 6f else 20f
        lengths[chosen] = length
        style = chosen
    }
    val current = style ?: return
    val range = when (current) {
        Style.PIN -> 4f..12f
        else -> 8f..64f
    }
    LaunchedEffect(current, length.toInt(), nonce) {
        copied = false
        password = runCatching { vault.generate(current, length.toInt().coerceIn(range.start.toInt(), range.endInclusive.toInt())) }.getOrDefault("")
    }
    fun choose(option: Style, size: Float) {
        style = option
        length = size
        lengths[option] = size
        scope.launch { app.settings.setGenerator(option.name, size.toInt()) }
    }
    Ungated {
        ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.veiled(), containerColor = Palette.surface) {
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
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(Style.STRONG to "Strong", Style.LETTERS to "Letters", Style.SYMBOLS to "Symbols", Style.PIN to "PIN").forEach { (option, name) ->
                        Pill(name, current == option, { choose(option, lengths[option] ?: if (option == Style.PIN) 6f else 20f) }, tag = "style:$name")
                    }
                }
                if (current != Style.STRONG) {
                    Text("Length ${length.toInt()}", color = Palette.muted, style = MaterialTheme.typography.labelMedium)
                    Slider(
                        value = length.coerceIn(range),
                        onValueChange = { length = it },
                        onValueChangeFinished = { choose(current, length) },
                        valueRange = range,
                        colors = SliderDefaults.colors(thumbColor = Palette.accent, activeTrackColor = Palette.accent, inactiveTrackColor = Palette.outline),
                    )
                } else {
                    Text("Easy to type, 20 characters, like Apple's strong passwords", color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    QuietButton("Another one", onClick = { nonce++ }, tag = "regenerate")
                    Spacer(Modifier.weight(1f))
                    QuietButton(if (copied) "Copied" else "Copy", onClick = {
                        view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                        Clipboard.copy(context, password, sensitive = true)
                        copied = true
                    }, tag = "copyGenerated")
                }
                Spacer(Modifier.height(4.dp))
                PrimaryButton(text = "Use this password", onClick = { onUse(password) }, enabled = password.isNotEmpty(), tag = "usePassword")
            }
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

private fun otpauthLabel(text: String): Pair<String?, String?> {
    val uri = runCatching { Uri.parse(text.trim()) }.getOrNull()?.takeIf { it.scheme.equals("otpauth", ignoreCase = true) } ?: return null to null
    val label = uri.path?.trim('/').orEmpty()
    val (prefix, account) = if (':' in label) label.substringBefore(':') to label.substringAfter(':') else null to label
    val issuer = uri.getQueryParameter("issuer")?.takeIf { it.isNotBlank() } ?: prefix
    return issuer?.trim()?.takeIf { it.isNotEmpty() } to account.trim().takeIf { it.isNotEmpty() }
}
