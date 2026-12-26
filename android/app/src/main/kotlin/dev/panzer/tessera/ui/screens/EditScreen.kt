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
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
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
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.runtime.saveable.rememberSaveable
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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
import dev.panzer.tessera.ui.BILLING_FIELDS
import dev.panzer.tessera.ui.BILLING_NAME
import dev.panzer.tessera.ui.CARD_EXPIRY
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.CARD_PIN
import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.FieldSpec
import dev.panzer.tessera.ui.MARKDOWN_OFF
import dev.panzer.tessera.ui.MARKDOWN_ON
import dev.panzer.tessera.ui.looksMarkdown
import dev.panzer.tessera.ui.rememberMarkdownHighlighting
import dev.panzer.tessera.ui.NOTES
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.MarkdownLinkDialog
import dev.panzer.tessera.ui.MarkdownView
import dev.panzer.tessera.ui.openWebLink
import dev.panzer.tessera.ui.components.DisabledReason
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
import uniffi.tessera.FieldProblem
import uniffi.tessera.FieldValue
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException
import uniffi.tessera.TotpDestination
import uniffi.tessera.cardFace
import uniffi.tessera.fieldProblem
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
    onGenerated: () -> Unit = {},
) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val draftKey = remember { if (id != null) "edit:$id" else "new:${newKind.name}:${generatedId.orEmpty()}:${newGroupId.orEmpty()}" }
    val space = remember { vault.space }
    val restored = remember { EditDrafts.get(draftKey, space) }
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
    var captured by remember { mutableStateOf<CapturedTotp?>(null) }
    var noteWebsites by rememberSaveable { mutableStateOf(false) }
    var tags by remember { mutableStateOf(restored?.tags ?: emptyList<Tag>()) }
    var markdown by remember { mutableStateOf(restored?.markdown) }
    var originalMarkdown by remember { mutableStateOf(restored?.originalMarkdown) }
    var markdownResolved by remember { mutableStateOf(restored?.markdownResolved ?: false) }
    var notesProtected by remember { mutableStateOf(restored?.notesProtected ?: false) }
    var preview by rememberSaveable { mutableStateOf(false) }
    var previewRevealed by remember(notesProtected) { mutableStateOf(false) }
    var pendingLink by rememberSaveable { mutableStateOf<String?>(null) }
    var totpProblem by rememberSaveable { mutableStateOf<String?>(null) }
    var askProblems by rememberSaveable { mutableStateOf(false) }
    var checked by rememberSaveable { mutableStateOf(false) }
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
        dropPasskey ||
        markdown != null
    val empty = title.isBlank() && kindFields.getValue(kind).all { values[it.name].isNullOrBlank() } && custom.all { it.value.isBlank() }
    val problemText: (FieldProblem) -> String = { problem ->
        resources.getString(
            when (problem) {
                FieldProblem.CARD_NUMBER -> R.string.problem_card_number
                FieldProblem.CARD_NUMBER_CHARACTERS -> R.string.problem_card_characters
                FieldProblem.EXPIRY -> R.string.problem_expiry
                FieldProblem.WEBSITE_SPACES -> R.string.problem_website_spaces
                FieldProblem.WEBSITE_ADDRESS -> R.string.problem_website_address
                FieldProblem.WEBSITE_DOMAIN -> R.string.problem_website_domain
            },
        )
    }
    val problemOf: (String, String?) -> String? = { name, value -> value?.let { fieldProblem(name, it) }?.let(problemText) }
    val shownFields = fieldsOf(kind, tags).map { it.name }
    val keptWebsites = Websites.lines(baseline[URLS])
    val problems = fieldsOf(kind, tags).filter { spec ->
        when (spec.name) {
            CARD_NUMBER, CARD_EXPIRY -> values[spec.name].orEmpty().trim() != baseline[spec.name].orEmpty().trim() && problemOf(spec.name, values[spec.name]) != null
            URLS -> Websites.lines(values[URLS]).any { it !in keptWebsites && problemOf(URLS, it) != null }
            else -> false
        }
    }.map { resources.getString(it.label) }

    fun cancel() {
        finished[0] = true
        EditDrafts.clear(draftKey, space)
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
        markdown = markdown,
        originalMarkdown = originalMarkdown,
        markdownResolved = markdownResolved,
        notesProtected = notesProtected,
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
                app.comeBack(space, route())
            }
            if (!finished[0]) {
                val value = latestDraft.value
                val changed = value.loaded && (id == null || value.title.trim() != value.baseline[TITLE].orEmpty().trim() ||
                    kindFields.getValue(value.kind).any { value.values[it.name].orEmpty().trim() != value.baseline[it.name].orEmpty().trim() } ||
                    value.custom != value.originalFields || value.group != value.originalGroup || value.dropPasskey || value.markdown != null)
                if (changed) EditDrafts.save(draftKey, value, space) else EditDrafts.clear(draftKey, space)
            }
        }
    }

    LaunchedEffect(stage) {
        if (stage == Stage.Locked && !finished[0] && loaded) {
            app.comeBack(space, route())
            val value = draft()
            val changed = id == null || value.title.trim() != value.baseline[TITLE].orEmpty().trim() ||
                kindFields.getValue(value.kind).any { value.values[it.name].orEmpty().trim() != value.baseline[it.name].orEmpty().trim() } ||
                value.custom != value.originalFields || value.group != value.originalGroup || value.dropPasskey || value.markdown != null
            if (changed) EditDrafts.save(draftKey, value, space) else EditDrafts.clear(draftKey, space)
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
        if (merge && item.revision != revision) return
        val next = EditRules.apply(draft(), item, merge)
        kind = next.kind
        tags = next.tags
        title = next.title
        values.clear()
        values.putAll(next.values)
        original.clear()
        original.putAll(next.original)
        baseline.clear()
        baseline.putAll(next.baseline)
        custom.clear()
        custom.addAll(next.custom)
        originalFields.clear()
        originalFields.addAll(next.originalFields)
        passkeyFields.clear()
        passkeyFields.addAll(next.passkeyFields)
        passkey = next.passkey
        dropPasskey = next.dropPasskey
        group = next.group
        originalGroup = next.originalGroup
        originalCustom.clear()
        originalCustom.addAll(next.originalCustom)
        revision = next.revision
        loaded = next.loaded
        markdown = next.markdown
        originalMarkdown = next.originalMarkdown
        markdownResolved = next.markdownResolved
        notesProtected = next.notesProtected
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
    fun save(confirmed: Boolean = false, accepted: Boolean = false) {
        if (id != null && !dirty) {
            cancel()
            return
        }
        if (id == null && empty) {
            onMessage(resources.getString(R.string.edit_add_something))
            return
        }
        if (id != null && !loaded) return
        if (!confirmed && !accepted && problems.isNotEmpty()) {
            checked = true
            askProblems = true
            return
        }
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
            val secret = values[TOTP]?.trim()?.takeIf { it.isNotEmpty() }
            val wrongTotp = secret?.let { runCatching { vault.checkTotp(it) }.exceptionOrNull() }
            if (wrongTotp != null) {
                totpProblem = describe(context, wrongTotp)
                checked = true
                busy = false
                return@launch
            }
            runCatching {
                val fields = EditRules.changes(draft(), id, fallbackTitle())
                val target = pendingGroup?.let { name -> vault.createGroup(name).also { group = it; pendingGroup = null } } ?: group
                if (id == null) vault.create(kind, fields, target) else {
                    vault.updateLoaded(id, revision, fields, target)
                    id
                }
            }.onSuccess { saved ->
                if (generatedId != null) {
                    val _ = runCatching { app.vault.forgetGenerated(generatedId) }
                }
                captured?.let { onMessage(resources.getString(it.message)) }
                captured = null
                finished[0] = true
                EditDrafts.clear(draftKey, space)
                onDone(saved)
            }.onFailure {
                captured = null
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

    LaunchedEffect(captured) {
        if (captured != null && !busy && replaceAsk == null && !askProblems) save()
    }

    if (!loaded) return

    val notes = values[NOTES].orEmpty()
    val detected = kind == Kind.NOTE && looksMarkdown(notes)
    val notesChanged = id == null || notes.trimEnd() != baseline[NOTES].orEmpty().trimEnd()
    val markdownOn = EditRules.markdownOn(originalMarkdown, markdown, markdownResolved, detected, notesChanged)
    val markdownDetected = EditRules.markdownDetected(originalMarkdown, markdown, markdownResolved, detected, notesChanged)
    val markdownHighlighting = rememberMarkdownHighlighting()
    val toggleMarkdown: (Boolean) -> Unit = { on ->
        val base = EditRules.markdownBase(originalMarkdown, markdownResolved, detected, notesChanged)
        markdown = if (on == base) null else if (on) MARKDOWN_ON else MARKDOWN_OFF
    }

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
                QuietButton(stringResource(R.string.edit_save), onClick = { save() }, tag = "save", enabled = id != null || !empty)
            }
        }
        if (id == null) {
            DisabledReason(stringResource(R.string.edit_save_needs_something), modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp), tag = "saveReason", show = empty)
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
                if (spec.name in BILLING_FIELDS) return@forEach
                if (spec.name == URLS) {
                    if (kind != Kind.NOTE) WebsitesField(values[URLS], problem = { problemOf(URLS, it) }, insist = checked) { values[URLS] = it }
                    return@forEach
                }
                TesseraTextField(
                    value = values[spec.name].orEmpty(),
                    onValueChange = {
                        values[spec.name] = it
                        if (spec.name == TOTP) totpProblem = null
                    },
                    label = stringResource(spec.label),
                    secret = (spec.secret && !spec.multiline && !(spec.name == CARD_NUMBER && fieldProblem(CARD_NUMBER, values[CARD_NUMBER].orEmpty()) == FieldProblem.CARD_NUMBER_CHARACTERS)) ||
                        (spec.name == NOTES && notesProtected),
                    singleLine = !spec.multiline,
                    monospace = spec.monospace,
                    keyboardType = spec.keyboard,
                    tag = "edit:${spec.name}",
                    typed = typedValue(spec.name, "")?.let { { text: String -> typedValue(spec.name, text) ?: text } },
                    shown = { typedShown(spec.name, it) },
                    problem = when (spec.name) {
                        CARD_NUMBER, CARD_EXPIRY -> problemOf(spec.name, values[spec.name])
                        TOTP -> totpProblem
                        else -> null
                    },
                    insist = checked,
                    highlight = markdownHighlighting.takeIf { spec.name == NOTES && markdownOn },
                    markdownLists = spec.name == NOTES && markdownOn,
                    trailing = when (spec.name) {
                        PASSWORD -> {
                            { IconAction(Icons.Rounded.AutoAwesome, stringResource(R.string.edit_generate), onClick = { generating = true }, tint = Palette.accent, tag = "generate") }
                        }
                        CARD_NUMBER -> cardFace(values[CARD_NUMBER].orEmpty(), null, 0u).label.takeIf { it.isNotEmpty() }?.let { network ->
                            {
                                val described = stringResource(R.string.edit_card_type, network)
                                Text(
                                    network,
                                    style = MaterialTheme.typography.labelLarge,
                                    color = Palette.muted,
                                    modifier = Modifier.padding(end = 12.dp).semantics { contentDescription = described }.testTag("cardType"),
                                )
                            }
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
                if (spec.name == CARD_PIN) BillingFields(values, fieldsOf(kind).filter { it.name in BILLING_FIELDS })
            }
            if (kind == Kind.NOTE) {
                QuietButton(
                    stringResource(if (preview) R.string.edit_hide_preview else R.string.edit_preview),
                    onClick = { preview = !preview },
                    flush = true,
                    tag = "previewToggle",
                )
                if (preview) {
                    Panel(Modifier.testTag("mdPreview")) {
                        Column(Modifier.padding(18.dp)) {
                            if (notesProtected) {
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                    Text(stringResource(R.string.field_note), style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.weight(1f))
                                    IconButton(onClick = { previewRevealed = !previewRevealed }, modifier = Modifier.testTag("mdPreviewReveal")) {
                                        Icon(
                                            if (previewRevealed) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                                            contentDescription = if (previewRevealed) stringResource(R.string.field_hide_named, stringResource(R.string.field_note)) else stringResource(R.string.field_show_named, stringResource(R.string.field_note)),
                                            tint = Palette.muted,
                                        )
                                    }
                                }
                            }
                            if (notesProtected && !previewRevealed) {
                                Text("••••••••••••", style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.testTag("mdPreviewMasked"))
                            } else if (notes.isBlank()) {
                                Text(stringResource(R.string.edit_preview_empty), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                            } else if (markdownOn) {
                                MarkdownView(notes, onLink = { pendingLink = it })
                            } else {
                                Text(notes, style = MaterialTheme.typography.bodyLarge, color = Palette.text, modifier = Modifier.testTag("mdPreviewPlain"))
                            }
                        }
                    }
                }
                if (noteWebsites || !values[URLS].isNullOrBlank()) {
                    WebsitesField(values[URLS], problem = { problemOf(URLS, it) }, insist = checked, focusFirst = noteWebsites) { values[URLS] = it }
                }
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
                            Text(stringResource(if ('\n' in shown) R.string.item_passkeys else R.string.item_passkey), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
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
            Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                if (kind == Kind.NOTE && !noteWebsites && values[URLS].isNullOrBlank()) {
                    Text(
                        stringResource(R.string.edit_add_website),
                        style = MaterialTheme.typography.labelLarge,
                        color = Palette.accent,
                        modifier = Modifier
                            .clickable(role = Role.Button) { noteWebsites = true }
                            .padding(vertical = 8.dp)
                            .testTag("addNoteWebsite"),
                    )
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
            }
            if (kind == Kind.NOTE) {
                Column {
                    SectionLabel(stringResource(R.string.edit_options))
                    Panel(Modifier.testTag("optionsPanel")) {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .toggleable(value = markdownOn, role = Role.Checkbox, onValueChange = toggleMarkdown)
                                .padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 12.dp)
                                .testTag("optionMarkdown"),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            SelectionMark(markdownOn)
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(stringResource(R.string.option_markdown), style = MaterialTheme.typography.bodyLarge, color = Palette.text)
                                Text(stringResource(R.string.option_markdown_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.padding(top = 2.dp))
                                if (markdownDetected) {
                                    Text(
                                        stringResource(R.string.option_markdown_detected),
                                        style = MaterialTheme.typography.labelSmall,
                                        color = Palette.muted,
                                        modifier = Modifier.padding(top = 2.dp).testTag("optionMarkdownDetected"),
                                    )
                                }
                            }
                        }
                    }
                }
            }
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
                                    EditDrafts.clear(draftKey, space)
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
                        finished[0] = true
                        EditDrafts.clear(draftKey, space)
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
                finished[0] = true
                EditDrafts.clear(draftKey, space)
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

    if (askProblems) {
        Ungated {
            AlertDialog(
                onDismissRequest = {
                    askProblems = false
                    captured = null
                },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.edit_problems_title)) },
                text = { Text(stringResource(R.string.edit_problems_text, problems.joinToString(" · ")), color = Palette.muted, modifier = Modifier.testTag("problemsText")) },
                confirmButton = {
                    TextButton(onClick = {
                        askProblems = false
                        captured = null
                    }, modifier = Modifier.testTag("fixProblems")) { Text(stringResource(R.string.edit_problems_fix)) }
                },
                dismissButton = {
                    TextButton(onClick = {
                        askProblems = false
                        save(accepted = true)
                    }, modifier = Modifier.testTag("saveAnyway")) { Text(stringResource(R.string.edit_problems_save), color = Palette.muted) }
                },
            )
        }
    }

    replaceAsk?.let { (oldAccount, newAccount) ->
        val site = title.trim().ifEmpty { baseline[TITLE].orEmpty() }
        Ungated {
            AlertDialog(
                onDismissRequest = {
                    replaceAsk = null
                    captured = null
                },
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
                dismissButton = {
                    TextButton(onClick = {
                        replaceAsk = null
                        captured = null
                    }) { Text(stringResource(R.string.entry_cancel)) }
                },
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
                                    val others = id != null && dirty
                                    val typedTitle = title
                                    val typedUsername = values[USERNAME]
                                    val label = otpauthLabel(scanned)
                                    values[TOTP] = normalized
                                    totpProblem = null
                                    if (title.isBlank() && destination != null) title = destination.title
                                    val suggested = destination?.username
                                    if (kind == Kind.LOGIN && values[USERNAME].isNullOrBlank() && suggested != null) {
                                        values[USERNAME] = suggested
                                    } else if (destination == null) {
                                        val (issuer, account) = label
                                        if (title.isBlank() && issuer != null) title = issuer
                                        if (kind == Kind.LOGIN && values[USERNAME].isNullOrBlank() && account != null) values[USERNAME] = account
                                    }
                                    val named = typedTitle.isNotBlank() || label.first != null || label.second != null ||
                                        !typedUsername.isNullOrBlank() || Websites.lines(values[URLS]).any { it.isNotBlank() }
                                    if (id != null || named) {
                                        captured = when {
                                            id == null -> CapturedTotp.New
                                            others -> CapturedTotp.WithChanges
                                            else -> CapturedTotp.Alone
                                        }
                                    } else {
                                        title = typedTitle
                                        if (typedUsername == null) values.remove(USERNAME) else values[USERNAME] = typedUsername
                                        onMessage(resources.getString(R.string.edit_totp_waiting))
                                    }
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
        }, onDismiss = { generating = false }, onAll = onGenerated)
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
        var groupTouched by remember { mutableStateOf(false) }
        Ungated {
            AlertDialog(
                onDismissRequest = { newGroup = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.edit_new_group)) },
                text = {
                    Column {
                        TesseraTextField(
                            value = name,
                            onValueChange = {
                                newGroup = it
                                groupTouched = true
                            },
                            label = stringResource(R.string.edit_name),
                            capitalize = true,
                            imeAction = ImeAction.Done,
                            onDone = { if (name.isNotBlank()) createGroup(name) },
                            tag = "groupName",
                        )
                        DisabledReason(stringResource(R.string.reason_group_name), modifier = Modifier.padding(top = 8.dp), tag = "groupNameReason", show = name.isBlank() && groupTouched)
                    }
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
        var fieldTouched by remember { mutableStateOf(false) }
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
                            onValueChange = {
                                name = it
                                fieldTouched = true
                            },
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
                        } else {
                            DisabledReason(stringResource(R.string.reason_field_name), modifier = Modifier.padding(top = 6.dp), tag = "fieldNameReason", show = name.isBlank() && fieldTouched)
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

    MarkdownLinkDialog(
        pendingLink,
        onDismiss = { pendingLink = null },
        onOpen = { url ->
            if (!openWebLink(context, url)) onMessage(resources.getString(R.string.item_no_app_for_link, url))
        },
        onCopy = { target ->
            Clipboard.copy(context, target, notesProtected)
            onMessage(Clipboard.copied(context, resources.getString(R.string.markdown_link_title), notesProtected))
        },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Generator(onUse: (String) -> Unit, onDismiss: () -> Unit, onAll: () -> Unit = {}) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val recent by app.generated.items.collectAsStateWithLifecycle()
    var password by remember { mutableStateOf("") }
    var nonce by remember { mutableIntStateOf(0) }
    var copied by remember { mutableStateOf(false) }
    val view = LocalView.current
    LaunchedEffect(nonce) {
        copied = false
        val generated = runCatching { vault.generate() }.getOrDefault("")
        withContext(Dispatchers.Main.immediate) { password = generated }
    }
    LaunchedEffect(Unit) { vault.refreshGeneratedList() }
    Ungated {
        ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.veiled(), containerColor = Palette.surface) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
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
                if (recent.isNotEmpty()) {
                    RecentPasswordsSection(
                        items = recent,
                        onUse = { item -> onUse(item.password) },
                        onCopy = { item -> Clipboard.copy(context, item.password, sensitive = true) },
                        modifier = Modifier.padding(top = 4.dp),
                        limit = 3,
                        onAll = { onDismiss(); onAll() },
                    )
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
        val hidden = TesseraApplication.of(context).vault.isHidden()
        val cached = WebsiteIcons.load(context, site, fetch = false)
        if (cached != null || asked == 0) icon = cached
        if (hidden) return@LaunchedEffect
        if (asked == 0) delay(ICON_REFRESH_DELAY_MILLIS)
        loading = true
        try {
            WebsiteIcons.refresh(context, site)?.let { icon = it }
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
private fun WebsitesField(text: String?, problem: (String) -> String?, insist: Boolean, focusFirst: Boolean = false, onChange: (String) -> Unit) {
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
        Text(stringResource(R.string.field_websites), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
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
                        problem = problem(row),
                        insist = insist,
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
    LaunchedEffect(Unit) { if (focusFirst && rows.all { it.isBlank() }) newest.requestFocus() }
}

@Composable
private fun BillingFields(values: MutableMap<String, String>, specs: List<FieldSpec>) {
    var open by rememberSaveable { mutableStateOf<Boolean?>(null) }
    val expanded = open ?: specs.any { !values[it.name].isNullOrBlank() }
    val title = stringResource(R.string.field_billing_address)
    Column {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClickLabel = title) { open = !expanded }
                .padding(vertical = 6.dp)
                .testTag("billingToggle"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.labelLarge, color = Palette.text)
                Text(stringResource(R.string.edit_billing_optional), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            }
            Icon(if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, contentDescription = null, tint = Palette.muted)
        }
        AnimatedVisibility(expanded, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Column(Modifier.padding(top = 10.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                specs.forEach { spec ->
                    TesseraTextField(
                        value = values[spec.name].orEmpty(),
                        onValueChange = { values[spec.name] = it },
                        label = stringResource(if (spec.name == BILLING_NAME) R.string.edit_billing_name else spec.label),
                        keyboardType = spec.keyboard,
                        tag = "edit:${spec.name}",
                    )
                }
            }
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

private enum class CapturedTotp(val message: Int) {
    New(R.string.edit_totp_saved_new),
    Alone(R.string.edit_totp_saved),
    WithChanges(R.string.edit_totp_saved_with_changes),
}
