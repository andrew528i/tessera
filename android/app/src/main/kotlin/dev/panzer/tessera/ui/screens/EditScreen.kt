package dev.panzer.tessera.ui.screens

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.net.Uri
import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.data.Websites
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SelectionMark
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Tile
import dev.panzer.tessera.ui.components.normalizeIcon
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.fieldsOf
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.FieldValue
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException
import uniffi.tessera.TotpDestination
import uniffi.tessera.totpReplacement
import uniffi.tessera.typedShown
import uniffi.tessera.typedValue

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditScreen(
    id: String?,
    newKind: Kind,
    onDone: (String) -> Unit,
    onCancel: () -> Unit,
    onTrashed: () -> Unit,
    onMessage: (String) -> Unit,
    onUndoable: (String, suspend () -> Unit) -> Unit,
    onOpen: (String) -> Unit,
    generatedId: String? = null,
    newGroupId: String? = null,
) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val draftKey = remember { if (id != null) "edit:$id" else "new:${newKind.name}:${generatedId.orEmpty()}:${newGroupId.orEmpty()}" }
    val restored = remember { EditDrafts.get(draftKey) }
    val stage by vault.stage.collectAsStateWithLifecycle()
    var kind by remember { mutableStateOf(restored?.kind ?: newKind) }
    var title by remember { mutableStateOf(restored?.title ?: "") }
    val values = remember { mutableStateMapOf<String, String>().also { it.putAll(restored?.values.orEmpty()) } }
    val original = remember { mutableStateMapOf<String, String>().also { it.putAll(restored?.original.orEmpty()) } }
    val baseline = remember { mutableStateMapOf<String, String>().also { it.putAll(restored?.baseline.orEmpty()) } }
    var pendingGroup by remember { mutableStateOf<String?>(null) }
    var scanNote by remember { mutableStateOf<String?>(null) }
    var scanAttempt by remember { mutableIntStateOf(0) }
    var cameraBlocked by remember { mutableStateOf(false) }
    val custom = remember { mutableStateListOf<CustomField>().also { it.addAll(restored?.custom.orEmpty()) } }
    val originalCustom = remember { mutableStateListOf<String>().also { it.addAll(restored?.originalCustom.orEmpty()) } }
    val originalFields = remember { mutableStateListOf<CustomField>().also { it.addAll(restored?.originalFields.orEmpty()) } }
    val passkeyFields = remember { mutableStateListOf<String>().also { it.addAll(restored?.passkeyFields.orEmpty()) } }
    var passkey by remember { mutableStateOf(restored?.passkey) }
    var dropPasskey by remember { mutableStateOf(restored?.dropPasskey ?: false) }
    var group by remember { mutableStateOf(restored?.group ?: newGroupId) }
    var originalGroup by remember { mutableStateOf(restored?.originalGroup ?: newGroupId) }
    var loaded by remember { mutableStateOf(id == null || restored?.loaded == true) }
    var revision by remember { mutableStateOf(restored?.revision.orEmpty()) }
    val finished = remember { booleanArrayOf(false) }
    var busy by remember { mutableStateOf(false) }
    var generating by remember { mutableStateOf(false) }
    var newGroup by remember { mutableStateOf<String?>(null) }
    var newField by remember { mutableStateOf(false) }
    var discarding by remember { mutableStateOf(false) }
    var confirmTrash by remember { mutableStateOf(false) }
    var duplicate by remember { mutableStateOf<String?>(null) }
    var scanning by remember { mutableStateOf(false) }
    var attach by remember { mutableStateOf<Pair<String, TotpDestination>?>(null) }
    var replaceAsk by remember { mutableStateOf<Pair<String, String>?>(null) }
    var tags by remember { mutableStateOf(restored?.tags ?: emptyList<Tag>()) }
    val titleFocus = remember { FocusRequester() }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        when {
            granted -> scanning = true
            (context as? Activity)?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == false -> cameraBlocked = true
            else -> onMessage(resources.getString(R.string.edit_camera_needed))
        }
    }
    val dirty = title.trim() != baseline[TITLE].orEmpty() ||
        kindFields.getValue(kind).any { values[it.name].orEmpty().trim() != baseline[it.name].orEmpty().trim() } ||
        custom.toList() != originalFields.toList() ||
        group != originalGroup ||
        pendingGroup != null ||
        dropPasskey
    val empty = title.isBlank() && kindFields.getValue(kind).all { values[it.name].isNullOrBlank() } && custom.all { it.value.isBlank() }

    fun cancel() {
        finished[0] = true
        EditDrafts.clear(draftKey)
        onCancel()
    }

    fun leave() {
        if (dirty) discarding = true else cancel()
    }

    LaunchedEffect(generatedId) {
        if (id != null || generatedId == null || restored != null) return@LaunchedEffect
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

    fun draft() = EditDraft(
        title = title,
        values = values.toMap(),
        baseline = baseline.toMap(),
        original = original.toMap(),
        custom = custom.toList(),
        originalFields = originalFields.toList(),
        originalCustom = originalCustom.toList(),
        passkeyFields = passkeyFields.toList(),
        passkey = passkey,
        dropPasskey = dropPasskey,
        group = group,
        originalGroup = originalGroup,
        kind = kind,
        tags = tags,
        revision = revision,
        loaded = loaded,
    )

    fun route(): String {
        if (id != null) return "edit/$id"
        var path = "new/${kind.name}"
        val query = listOfNotNull(
            generatedId?.takeIf { it.isNotEmpty() }?.let { "generated=${Uri.encode(it)}" },
            (pendingGroup ?: group)?.takeIf { it.isNotEmpty() }?.let { "group=${Uri.encode(it)}" },
        )
        if (query.isNotEmpty()) path += "?" + query.joinToString("&")
        return path
    }

    val latestDraft = rememberUpdatedState(draft())
    DisposableEffect(draftKey) {
        onDispose {
            if (vault.stage.value == Stage.Locked && !finished[0]) {
                app.pendingRoute = route()
            }
            if (!finished[0]) {
                val value = latestDraft.value
                if (value.loaded && (id == null || value.title.trim() != value.baseline[TITLE].orEmpty().trim() ||
                        kindFields.getValue(value.kind).any { value.values[it.name].orEmpty().trim() != value.baseline[it.name].orEmpty().trim() } ||
                        value.custom != value.originalFields || value.group != value.originalGroup || value.dropPasskey)) {
                    EditDrafts.save(draftKey, value)
                }
            }
        }
    }

    LaunchedEffect(stage) {
        if (stage == Stage.Locked && !finished[0] && loaded) {
            app.pendingRoute = route()
            EditDrafts.save(draftKey, draft())
        }
    }

    LaunchedEffect(loaded) {
        if (loaded && id == null && generatedId == null) titleFocus.requestFocus()
    }

    fun fallbackTitle(): String =
        Websites.lines(values[URLS]).firstNotNullOfOrNull { Search.site(it) }?.let { Matcher.title(Target(it, null)) }
            ?: values[USERNAME]?.trim()?.takeIf { it.isNotEmpty() }
            ?: resources.getString(kindNames.getValue(kind))

    fun applyItem(item: ItemDetails, merge: Boolean) {
        val freshValues = mutableMapOf<String, String>()
        val freshOriginal = mutableMapOf<String, String>()
        val freshCustom = mutableListOf<CustomField>()
        var freshTitle = ""
        item.fields.forEach { field ->
            when {
                field.name.startsWith(PASSKEY) -> return@forEach
                field.name == TITLE -> {
                    freshTitle = field.value
                    freshOriginal[TITLE] = field.value
                }
                kindFields.getValue(item.entry.kind).any { it.name == field.name } -> {
                    val typed = typedValue(field.name, field.value) ?: field.value
                    freshValues[field.name] = typed
                    freshOriginal[field.name] = typed
                }
                else -> {
                    freshCustom += CustomField(field.name.removePrefix(CUSTOM), field.value, field.protected)
                    freshOriginal[field.name] = field.value
                }
            }
        }
        val named = item.fields.associate { it.name to it.value }
        val freshPasskey = named[PASSKEY_RP]?.takeIf { it.isNotEmpty() }?.let { rp ->
            listOfNotNull(rp, named[PASSKEY_NAME]?.ifEmpty { null }).joinToString("  ·  ")
        }
        if (merge && item.revision != revision) return
        val savedTitle = title
        val savedValues = values.toMap()
        val savedCustom = custom.toList()
        val savedBaseline = baseline.toMap()
        val savedOriginalFields = originalFields.toList()
        val savedGroup = group
        val savedOriginalGroup = originalGroup
        val savedDropPasskey = dropPasskey
        kind = item.entry.kind
        tags = item.entry.tags
        title = freshTitle
        values.clear()
        values.putAll(freshValues)
        original.clear()
        original.putAll(freshOriginal)
        baseline.clear()
        baseline.putAll(freshOriginal)
        custom.clear()
        custom.addAll(freshCustom)
        originalFields.clear()
        originalFields.addAll(freshCustom)
        passkeyFields.clear()
        passkeyFields.addAll(item.fields.map { it.name }.filter { it.startsWith(PASSKEY) })
        passkey = freshPasskey
        dropPasskey = false
        group = item.entry.groupId
        originalGroup = item.entry.groupId
        originalCustom.clear()
        originalCustom.addAll(
            freshOriginal.keys.filter { name ->
                name != TITLE && !name.startsWith(PASSKEY) && kindFields.getValue(item.entry.kind).none { it.name == name }
            },
        )
        revision = item.revision
        loaded = true
        if (!merge) return
        if (savedTitle.trim() != savedBaseline[TITLE].orEmpty().trim()) title = savedTitle
        kindFields.getValue(kind).forEach { spec ->
            val name = spec.name
            if (savedValues[name].orEmpty().trim() != savedBaseline[name].orEmpty().trim()) {
                values[name] = savedValues[name].orEmpty()
            }
        }
        if (savedCustom != savedOriginalFields) {
            custom.clear()
            custom.addAll(savedCustom)
        }
        if (savedGroup != savedOriginalGroup) group = savedGroup
        dropPasskey = savedDropPasskey
    }

    LaunchedEffect(id) {
        if (id == null) return@LaunchedEffect
        runCatching { vault.item(id) }.onSuccess { item ->
            applyItem(item, merge = restored != null)
        }.onFailure {
            onMessage(describe(context, it))
            cancel()
        }
    }
    fun save(confirmed: Boolean = false) {
        if (id != null && !dirty) {
            cancel()
            return
        }
        if (id == null && empty) {
            onMessage(resources.getString(R.string.edit_add_something))
            return
        }
        if (id != null && !loaded) return
        val oldTotp = baseline[TOTP].orEmpty().trim()
        val newTotp = values[TOTP].orEmpty().trim()
        if (!confirmed && id != null && oldTotp.isNotEmpty() && newTotp.isNotEmpty() && oldTotp != newTotp) {
            val site = baseline[TITLE].orEmpty().ifBlank { title.trim() }
            val found = runCatching { totpReplacement(oldTotp, newTotp, site) }.getOrNull()
            if (found != null) {
                replaceAsk = found.oldAccount to found.newAccount
                return
            }
        }
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                values[TOTP]?.trim()?.takeIf { it.isNotEmpty() }?.let { secret ->
                    runCatching { vault.checkTotp(secret) }.onFailure { throw IllegalArgumentException(resources.getString(R.string.edit_totp_invalid, describe(context, it))) }
                }
                val specs = kindFields.getValue(kind)
                val finalTitle = title.trim().ifEmpty { fallbackTitle() }
                val fields = buildList {
                    if (id == null || finalTitle != baseline[TITLE].orEmpty().trim()) {
                        add(FieldValue(TITLE, finalTitle, false))
                    }
                    specs.forEach { spec ->
                        val now = when {
                            spec.multiline -> values[spec.name].orEmpty().trimEnd()
                            else -> values[spec.name].orEmpty().trim()
                        }
                        val was = when {
                            spec.multiline -> baseline[spec.name].orEmpty().trimEnd()
                            else -> baseline[spec.name].orEmpty().trim()
                        }
                        if (id == null) {
                            if (now.isNotEmpty() || original.containsKey(spec.name)) add(FieldValue(spec.name, now.ifEmpty { null }, spec.secret))
                        } else if (now != was) {
                            add(FieldValue(spec.name, now.ifEmpty { null }, spec.secret))
                        }
                    }
                    val kept = custom.filter { it.name.isNotBlank() }.map { CUSTOM + it.name.trim() }.toSet()
                    custom.filter { it.name.isNotBlank() }.forEach { field ->
                        val key = CUSTOM + field.name.trim()
                        val old = originalFields.firstOrNull { it.name == field.name.trim() }
                        if (id == null || old == null || old.value != field.value || old.protected != field.protected) {
                            add(FieldValue(key, field.value.ifEmpty { null }, field.protected))
                        }
                    }
                    originalCustom.filter { id != null && it !in kept }.forEach { add(FieldValue(it, null, false)) }
                    if (dropPasskey) passkeyFields.forEach { add(FieldValue(it, null, false)) }
                }
                val target = pendingGroup?.let { name -> vault.createGroup(name).also { group = it; pendingGroup = null } } ?: group
                if (id == null) vault.create(kind, fields, target) else {
                    vault.updateLoaded(id, revision, fields, target)
                    id
                }
            }.onSuccess { saved ->
                if (generatedId != null) {
                    val _ = runCatching { app.vault.forgetGenerated(generatedId) }
                }
                finished[0] = true
                EditDrafts.clear(draftKey)
                onDone(saved)
            }.onFailure {
                when (it) {
                    is TesseraException.Conflict -> onMessage(resources.getString(R.string.edit_conflict))
                    is TesseraException.Duplicate -> duplicate = it.id
                    else -> onMessage(describe(context, it))
                }
            }
            busy = false
        }
    }

    BackHandler { leave() }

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
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.entry_cancel), { leave() }, tag = "cancel")
            Text(
                stringResource(if (id == null) newTitle(kind) else R.string.edit_heading),
                style = MaterialTheme.typography.titleLarge,
                color = Palette.text,
                modifier = Modifier.weight(1f),
            )
            if (busy) {
                CircularProgressIndicator(modifier = Modifier.padding(end = 20.dp).size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
            } else {
                QuietButton(stringResource(R.string.edit_save), onClick = { save() }, tag = "save")
            }
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Row(verticalAlignment = Alignment.Bottom) {
                SiteIcon(title, Websites.lines(values[URLS]).firstOrNull()?.let(Search::site))
                Spacer(Modifier.width(12.dp))
                TesseraTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = stringResource(R.string.field_title),
                    modifier = Modifier.weight(1f),
                    capitalize = true,
                    tag = "edit:title",
                    focusRequester = titleFocus,
                )
            }
            fieldsOf(kind, tags).forEach { spec ->
                if (spec.name == URLS) {
                    WebsitesField(values[URLS]) { values[URLS] = it }
                    return@forEach
                }
                TesseraTextField(
                    value = values[spec.name].orEmpty(),
                    onValueChange = { values[spec.name] = it },
                    label = stringResource(spec.label),
                    secret = spec.secret && !spec.multiline,
                    singleLine = !spec.multiline,
                    monospace = spec.monospace,
                    keyboardType = spec.keyboard,
                    tag = "edit:${spec.name}",
                    typed = typedValue(spec.name, "")?.let { { text: String -> typedValue(spec.name, text) ?: text } },
                    shown = { typedShown(spec.name, it) },
                    trailing = when (spec.name) {
                        PASSWORD -> {
                            { IconAction(Icons.Rounded.AutoAwesome, stringResource(R.string.edit_generate), onClick = { generating = true }, tint = Palette.accent, tag = "generate") }
                        }
                        TOTP -> {
                            {
                                IconAction(Icons.Rounded.QrCodeScanner, stringResource(R.string.edit_scan_totp), onClick = {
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
                    trailing = { IconAction(Icons.Rounded.Close, stringResource(R.string.entry_remove_named, field.name), onClick = { custom.removeAt(index) }, tint = Palette.muted) },
                )
            }
            passkey?.let { shown ->
                Panel(Modifier.testTag("editPasskey")) {
                    Row(Modifier.padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(stringResource(R.string.item_passkey), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                            Text(
                                shown,
                                style = MaterialTheme.typography.bodyLarge,
                                color = if (dropPasskey) Palette.faint else Palette.text,
                                textDecoration = if (dropPasskey) TextDecoration.LineThrough else null,
                            )
                            if (dropPasskey) {
                                Text(stringResource(R.string.edit_passkey_removed_on_save), style = MaterialTheme.typography.bodyMedium, color = Palette.warning, modifier = Modifier.padding(top = 4.dp))
                            }
                        }
                        QuietButton(
                            stringResource(if (dropPasskey) R.string.edit_passkey_keep else R.string.edit_passkey_remove),
                            onClick = { dropPasskey = !dropPasskey },
                            color = if (dropPasskey) Palette.accent else Palette.danger,
                            tag = "removePasskey",
                        )
                    }
                }
            }
            Text(
                stringResource(R.string.edit_add_field),
                style = MaterialTheme.typography.labelLarge,
                color = Palette.accent,
                modifier = Modifier
                    .clickable(role = Role.Button, onClick = { newField = true })
                    .padding(vertical = 8.dp)
                    .testTag("addField"),
            )
            Column {
                SectionLabel(stringResource(R.string.edit_group))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    item {
                        Pill(stringResource(R.string.entry_general), group == null && pendingGroup == null, {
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
                    pendingGroup?.let { name -> item { Pill(stringResource(R.string.edit_pending_group, name), true, {}, tag = "pick:pending") } }
                    item { Pill(stringResource(R.string.edit_new_group_pill), false, { newGroup = "" }, tag = "pick:new") }
                }
            }
            if (id != null) {
                OutlinedButton(stringResource(R.string.item_move_to_trash), onClick = { confirmTrash = true }, modifier = Modifier.padding(top = 8.dp), color = Palette.danger, tag = "trash")
            }
        }
    }

    if (confirmTrash && id != null) {
        Ungated {
            AlertDialog(
                onDismissRequest = { confirmTrash = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_move_to_trash_question)) },
                text = { Text(stringResource(R.string.item_trash_explanation)) },
                confirmButton = {
                    TextButton(onClick = {
                        confirmTrash = false
                        scope.launch(Dispatchers.Main.immediate) {
                            val trashed = baseline[TITLE].orEmpty()
                            runCatching { vault.trash(id) }
                                .onSuccess {
                                    finished[0] = true
                                    EditDrafts.clear(draftKey)
                                    onTrashed()
                                    onUndoable(resources.getString(R.string.item_moved_to_trash, trashed)) { vault.restore(id) }
                                }
                                .onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmTrash")) { Text(stringResource(R.string.item_move_to_trash), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { confirmTrash = false }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    duplicate?.let { existing ->
        Ungated {
            AlertDialog(
                onDismissRequest = { duplicate = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.error_duplicate)) },
                text = { Text(stringResource(if (kind == Kind.LOGIN) R.string.edit_duplicate_login else R.string.edit_duplicate_other), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        duplicate = null
                        onOpen(existing)
                    }, modifier = Modifier.testTag("openExisting")) { Text(stringResource(R.string.edit_open_existing)) }
                },
                dismissButton = { TextButton(onClick = { duplicate = null }, modifier = Modifier.testTag("keepEditing")) { Text(stringResource(R.string.edit_keep_editing)) } },
            )
        }
    }

    fun attachTo(target: String, label: String, uri: String) {
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val item = runCatching { vault.item(target) }.getOrNull() ?: throw TesseraException.NotFound()
                vault.updateLoaded(target, item.revision, listOf(FieldValue(TOTP, uri, true)), item.entry.groupId)
            }.onSuccess {
                attach = null
                busy = false
                onMessage(resources.getString(R.string.edit_totp_saved_to, label))
                onDone(target)
            }.onFailure {
                busy = false
                attach = null
                onMessage(describe(context, it))
            }
        }
    }

    attach?.let { (uri, destination) ->
        val target = destination.existingId ?: return@let
        val label = destination.title
        val newAccount = otpauthLabel(uri).let { (issuer, account) -> account ?: issuer ?: label }
        Ungated {
            AlertDialog(
                onDismissRequest = { attach = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = {
                    Text(if (destination.replace) stringResource(R.string.edit_totp_replace_title) else stringResource(R.string.edit_totp_attach_title, label))
                },
                text = {
                    if (destination.replace) {
                        Text(
                            stringResource(R.string.edit_totp_replace_message, label, destination.oldAccount ?: label, newAccount),
                            color = Palette.muted,
                        )
                    }
                },
                confirmButton = {
                    TextButton(onClick = { attachTo(target, label, uri) }, modifier = Modifier.testTag("totpAttach")) {
                        Text(stringResource(if (destination.replace) R.string.edit_totp_replace_button else R.string.edit_save))
                    }
                },
                dismissButton = { TextButton(onClick = { attach = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    replaceAsk?.let { (oldAccount, newAccount) ->
        val site = title.trim().ifEmpty { baseline[TITLE].orEmpty() }
        Ungated {
            AlertDialog(
                onDismissRequest = { replaceAsk = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.edit_totp_replace_title)) },
                text = { Text(stringResource(R.string.edit_totp_replace_message, site, oldAccount, newAccount), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        replaceAsk = null
                        save(true)
                    }, modifier = Modifier.testTag("confirmTotpReplace")) { Text(stringResource(R.string.edit_totp_replace_button), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { replaceAsk = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    if (scanning) {
        Ungated {
            Dialog(onDismissRequest = { scanning = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
                Column(
                    Modifier.fillMaxWidth().padding(20.dp).veiled().clip(MaterialTheme.shapes.large).background(Palette.surface).padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text(stringResource(R.string.edit_scan_totp), style = MaterialTheme.typography.titleLarge, color = Palette.text)
                    Text(scanNote ?: stringResource(R.string.edit_scan_hint), color = if (scanNote != null) Palette.warning else Palette.muted, style = MaterialTheme.typography.bodyMedium)
                    key(scanAttempt) {
                        QrScanner(
                            onResult = { scanned ->
                                scope.launch(Dispatchers.Main.immediate) {
                                    if (runCatching { vault.checkTotp(scanned) }.isFailure) {
                                        scanNote = resources.getString(R.string.edit_scan_not_totp)
                                        scanAttempt++
                                        return@launch
                                    }
                                    val normalized = scanned.trim()
                                    scanning = false
                                    scanNote = null
                                    val destination = if (id == null) runCatching { vault.totpDestination(normalized) }.getOrNull() else null
                                    if (id == null && destination?.existingId != null) {
                                        attach = normalized to destination
                                        return@launch
                                    }
                                    values[TOTP] = normalized
                                    if (title.isBlank() && destination != null) title = destination.title
                                    val suggested = destination?.username
                                    if (kind == Kind.LOGIN && values[USERNAME].isNullOrBlank() && suggested != null) {
                                        values[USERNAME] = suggested
                                    } else if (destination == null) {
                                        val (issuer, account) = otpauthLabel(scanned)
                                        if (title.isBlank() && issuer != null) title = issuer
                                        if (kind == Kind.LOGIN && values[USERNAME].isNullOrBlank() && account != null) values[USERNAME] = account
                                    }
                                    onMessage(resources.getString(R.string.edit_totp_added))
                                }
                            },
                            modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.medium),
                        )
                    }
                    QuietButton(stringResource(R.string.entry_cancel), onClick = { scanning = false }, modifier = Modifier.align(Alignment.End))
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
                title = { Text(stringResource(R.string.edit_discard_question)) },
                text = { Text(if (id == null) stringResource(R.string.edit_discard_new) else stringResource(R.string.edit_discard_existing), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        discarding = false
                        cancel()
                    }, modifier = Modifier.testTag("discard")) { Text(stringResource(R.string.edit_discard), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { discarding = false }) { Text(stringResource(R.string.edit_keep_editing)) } },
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
                title = { Text(stringResource(R.string.edit_camera_off)) },
                text = { Text(stringResource(R.string.edit_camera_off_explanation), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        cameraBlocked = false
                        Grants(context).appInfo()
                    }) { Text(stringResource(R.string.edit_open_app_info)) }
                },
                dismissButton = { TextButton(onClick = { cameraBlocked = false }) { Text(stringResource(R.string.edit_not_now)) } },
            )
        }
    }

    newGroup?.let { name ->
        Ungated {
            AlertDialog(
                onDismissRequest = { newGroup = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.edit_new_group)) },
                text = {
                    TesseraTextField(
                        value = name,
                        onValueChange = { newGroup = it },
                        label = stringResource(R.string.edit_name),
                        capitalize = true,
                        imeAction = ImeAction.Done,
                        onDone = { if (name.isNotBlank()) createGroup(name) },
                        tag = "groupName",
                    )
                },
                confirmButton = {
                    TextButton(onClick = { createGroup(name) }, enabled = name.isNotBlank(), modifier = Modifier.testTag("createGroup")) { Text(stringResource(R.string.edit_create)) }
                },
                dismissButton = { TextButton(onClick = { newGroup = null }) { Text(stringResource(R.string.entry_cancel)) } },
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
                title = { Text(stringResource(R.string.edit_new_field)) },
                text = {
                    Column {
                        TesseraTextField(
                            value = name,
                            onValueChange = { name = it },
                            label = stringResource(R.string.edit_name),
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
                            Text(stringResource(R.string.edit_field_exists), color = Palette.danger, style = MaterialTheme.typography.bodySmall)
                        }
                        Row(
                            Modifier
                                .toggleable(value = hidden, role = Role.Checkbox, onValueChange = { hidden = it })
                                .padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            SelectionMark(hidden)
                            Spacer(Modifier.width(12.dp))
                            Text(stringResource(R.string.edit_hidden_value), color = Palette.text)
                        }
                    }
                },
                confirmButton = {
                    TextButton(onClick = {
                        custom += CustomField(name.trim(), "", hidden)
                        newField = false
                    }, enabled = name.isNotBlank() && custom.none { it.name == name.trim() }) { Text(stringResource(R.string.edit_add)) }
                },
                dismissButton = { TextButton(onClick = { newField = false }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Generator(onUse: (String) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    var password by remember { mutableStateOf("") }
    var nonce by remember { mutableIntStateOf(0) }
    var copied by remember { mutableStateOf(false) }
    val view = LocalView.current
    LaunchedEffect(nonce) {
        copied = false
        val generated = runCatching { vault.generate() }.getOrDefault("")
        withContext(Dispatchers.Main.immediate) { password = generated }
    }
    Ungated {
        ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.veiled(), containerColor = Palette.surface) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Text(stringResource(R.string.generator_title), style = MaterialTheme.typography.titleLarge, color = Palette.text)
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
                Row(verticalAlignment = Alignment.CenterVertically) {
                    QuietButton(stringResource(R.string.edit_generate), onClick = { nonce++ }, tag = "regenerate")
                    Spacer(Modifier.weight(1f))
                    QuietButton(if (copied) stringResource(R.string.generator_copied) else stringResource(R.string.generator_copy), onClick = {
                        view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                        Clipboard.copy(context, password, sensitive = true)
                        copied = true
                    }, tag = "copyGenerated")
                }
                Spacer(Modifier.height(4.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    PrimaryButton(text = stringResource(R.string.generator_use), onClick = { onUse(password) }, enabled = password.isNotEmpty(), tag = "usePassword")
                }
            }
        }
    }
}

@Composable
private fun SiteIcon(title: String, site: String?) {
    val context = LocalContext.current
    var icon by remember { mutableStateOf<ImageBitmap?>(null) }
    var asked by remember(site) { mutableIntStateOf(0) }
    var loading by remember { mutableStateOf(false) }
    LaunchedEffect(site, asked) {
        if (site == null) {
            icon = null
            return@LaunchedEffect
        }
        val cached = WebsiteIcons.load(context, site, fetch = false)
        if (cached != null || asked == 0) icon = cached?.let(::normalizeIcon)
        if (asked == 0) delay(ICON_REFRESH_DELAY_MILLIS)
        loading = true
        try {
            WebsiteIcons.refresh(context, site)?.let { icon = normalizeIcon(it) }
        } finally {
            loading = false
        }
    }
    val refresh = stringResource(R.string.edit_refresh_icon)
    Box(contentAlignment = Alignment.Center) {
        Tile(
            title,
            icon,
            52.dp,
            Modifier.clickable(enabled = site != null && !loading, role = Role.Button, onClickLabel = refresh) { asked++ }.testTag("siteIcon"),
        )
        if (loading && asked > 0) CircularProgressIndicator(modifier = Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
    }
}

@Composable
private fun WebsitesField(text: String?, onChange: (String) -> Unit) {
    val rows = Websites.lines(text)
    val latestRows by rememberUpdatedState(rows)
    val latestChange by rememberUpdatedState(onChange)
    val ids = remember { mutableListOf<Long>() }
    var nextId by remember { mutableLongStateOf(0L) }
    while (ids.size < rows.size) ids.add(nextId++)
    while (ids.size > rows.size) ids.removeAt(ids.lastIndex)
    val newest = remember { FocusRequester() }
    var added by remember { mutableStateOf(false) }
    var dragging by remember { mutableStateOf<Int?>(null) }
    var offset by remember { mutableFloatStateOf(0f) }
    var step by remember { mutableFloatStateOf(0f) }
    val gap = with(LocalDensity.current) { 8.dp.toPx() }
    fun landing(from: Int): Int = if (step > 0f) (from + (offset / step).roundToInt()).coerceIn(0, latestRows.lastIndex) else from
    val target = dragging?.let(::landing)
    fun replaced(change: (MutableList<String>) -> Unit) = latestChange(latestRows.toMutableList().also(change).joinToString("\n"))
    fun moved(from: Int, to: Int) {
        if (from == to) return
        ids.add(to, ids.removeAt(from))
        replaced { it.add(to, it.removeAt(from)) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.field_websites), style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.padding(start = 4.dp))
        rows.forEachIndexed { index, row ->
            key(ids[index]) {
                val position by rememberUpdatedState(index)
                val from = dragging
                val shift by animateFloatAsState(
                    when {
                        from == null || target == null || index == from -> 0f
                        index in (from + 1)..target -> -step
                        index in target until from -> step
                        else -> 0f
                    },
                    label = "website",
                )
                Row(
                    modifier = Modifier
                        .zIndex(if (index == dragging) 1f else 0f)
                        .graphicsLayer { translationY = if (index == dragging) offset else shift }
                        .onSizeChanged { step = it.height + gap },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (rows.size > 1) {
                        Icon(
                            Icons.Rounded.DragHandle,
                            contentDescription = stringResource(R.string.edit_move_website),
                            tint = Palette.muted,
                            modifier = Modifier
                                .padding(end = 8.dp)
                                .size(24.dp)
                                .pointerInput(Unit) {
                                    detectVerticalDragGestures(
                                        onDragStart = {
                                            dragging = position
                                            offset = 0f
                                        },
                                        onVerticalDrag = { change, amount ->
                                            change.consume()
                                            offset += amount
                                        },
                                        onDragEnd = {
                                            val to = landing(position)
                                            dragging = null
                                            offset = 0f
                                            moved(position, to)
                                        },
                                        onDragCancel = {
                                            dragging = null
                                            offset = 0f
                                        },
                                    )
                                }
                                .testTag("moveWebsite:$index"),
                        )
                    }
                    TesseraTextField(
                        value = row,
                        onValueChange = { value -> replaced { it[index] = value.replace("\n", "").trimStart() } },
                        label = "",
                        modifier = Modifier.weight(1f),
                        keyboardType = KeyboardType.Uri,
                        tag = "edit:urls:$index",
                        focusRequester = if (index == rows.lastIndex) newest else null,
                        trailing = if (rows.size > 1 || row.isNotEmpty()) {
                            {
                                IconAction(
                                    Icons.Rounded.Close,
                                    stringResource(R.string.edit_remove_website),
                                    onClick = {
                                        ids.removeAt(index)
                                        replaced { it.removeAt(index) }
                                    },
                                    tint = Palette.muted,
                                    tag = "removeWebsite:$index",
                                )
                            }
                        } else {
                            null
                        },
                    )
                }
            }
        }
        Text(
            stringResource(R.string.edit_add_website),
            style = MaterialTheme.typography.labelLarge,
            color = Palette.accent,
            modifier = Modifier
                .clickable(role = Role.Button) {
                    onChange(rows.joinToString("\n") + "\n")
                    added = true
                }
                .padding(vertical = 8.dp)
                .testTag("addWebsite"),
        )
    }
    LaunchedEffect(rows.size) {
        if (added) {
            newest.requestFocus()
            added = false
        }
    }
}

@StringRes
private fun newTitle(kind: Kind): Int = when (kind) {
    Kind.LOGIN -> R.string.edit_new_login
    Kind.NOTE -> R.string.edit_new_note
    Kind.CARD -> R.string.edit_new_card
    Kind.SSH -> R.string.edit_new_ssh
}

private fun otpauthLabel(text: String): Pair<String?, String?> {
    val uri = runCatching { text.trim().toUri() }.getOrNull()?.takeIf { it.scheme.equals("otpauth", ignoreCase = true) } ?: return null to null
    val label = uri.path?.trim('/').orEmpty()
    val (prefix, account) = if (':' in label) label.substringBefore(':') to label.substringAfter(':') else null to label
    val issuer = uri.getQueryParameter("issuer")?.takeIf { it.isNotBlank() } ?: prefix
    return issuer?.trim()?.takeIf { it.isNotEmpty() } to account.trim().takeIf { it.isNotEmpty() }
}

private const val ICON_REFRESH_DELAY_MILLIS = 700L
