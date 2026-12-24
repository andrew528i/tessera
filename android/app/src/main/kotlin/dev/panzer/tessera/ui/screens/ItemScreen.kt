package dev.panzer.tessera.ui.screens

import android.content.Context
import android.content.Intent
import android.view.WindowManager
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.AttachFile
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Key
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
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.panzer.tessera.Features
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Apps
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.BILLING_FIELDS
import dev.panzer.tessera.ui.CARD_CVV
import dev.panzer.tessera.ui.CARD_FIELDS
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.CARD_PIN
import dev.panzer.tessera.ui.NOTES
import dev.panzer.tessera.ui.FieldSpec
import dev.panzer.tessera.ui.MarkdownItem
import dev.panzer.tessera.ui.MarkdownLinkDialog
import dev.panzer.tessera.ui.MarkdownView
import dev.panzer.tessera.ui.components.CopyButton
import dev.panzer.tessera.ui.markdownPlainText
import dev.panzer.tessera.ui.markdownTooLarge
import dev.panzer.tessera.ui.plainSpans
import dev.panzer.tessera.ui.openWebLink
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.TOTP
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.BankCard
import dev.panzer.tessera.ui.components.Countdown
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.FieldRow
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.QrCode
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TagLabel
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Tile
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.fieldsOf
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.kindNames
import dev.panzer.tessera.ui.label
import dev.panzer.tessera.ui.spacedCode
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.EntryPasskey
import uniffi.tessera.Field
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException
import uniffi.tessera.maskedValue
import uniffi.tessera.shownValue
import uniffi.tessera.wifiQrPayload

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun ItemScreen(id: String, onBack: () -> Unit, onEdit: () -> Unit, onHistory: () -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val view = androidx.compose.ui.platform.LocalView.current
    val vault = TesseraApplication.of(context).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val cached = remember(id) { vault.cachedOpening(id) }
    var item by remember { mutableStateOf(cached?.item) }
    var code by remember { mutableStateOf(cached?.code?.getOrNull()) }
    var totpBroken by remember { mutableStateOf(cached?.code?.exceptionOrNull() is TesseraException.Invalid) }
    var saving by remember { mutableStateOf<AttachmentInfo?>(null) }
    var attaching by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<AttachmentInfo?>(null) }
    var sharing by remember { mutableStateOf(false) }
    var exporting by remember { mutableStateOf<String?>(null) }
    var naming by remember { mutableStateOf<EntryPasskey?>(null) }
    var unkeying by remember { mutableStateOf<EntryPasskey?>(null) }
    var passkeyOpen by rememberSaveable(id) { mutableStateOf<String?>(null) }
    var pendingLink by rememberSaveable(id) { mutableStateOf<String?>(null) }
    var noteRevealed by remember(id) { mutableStateOf(false) }
    var marking by remember(id) { mutableStateOf(false) }
    var exported by remember { mutableStateOf<String?>(null) }
    val pages = rememberPagerState { 2 }
    var back by rememberSaveable(id) { mutableStateOf(false) }
    val now = rememberNow()

    LaunchedEffect(id, entries) {
        val opening = vault.preloadItem(id)
        if (opening == null) {
            onBack()
        } else {
            code = opening.code?.getOrNull()
            totpBroken = opening.code?.exceptionOrNull() is TesseraException.Invalid
            item = opening.item
        }
    }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(item?.entry?.hasTotp) {
        if (item?.entry?.hasTotp != true) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                delay(1000)
                val fresh = runCatching { vault.totp(id) }
                code = fresh.getOrNull()
                totpBroken = fresh.exceptionOrNull() is TesseraException.Invalid
            }
        }
    }
    val savePasskey = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val text = exported
        exported = null
        if (uri != null && text != null) {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    withContext(Dispatchers.IO) {
                        context.contentResolver.openOutputStream(uri)?.use { it.write(text.toByteArray()) } ?: error(resources.getString(R.string.backup_unwritable))
                    }
                }.onSuccess { onMessage(resources.getString(R.string.item_passkey_exported)) }.onFailure { onMessage(describe(context, it)) }
            }
        }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val attachment = saving
        saving = null
        if (uri != null && attachment != null) {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    val data = vault.attachment(id, attachment)
                    context.contentResolver.openOutputStream(uri)?.use { it.write(data) } ?: error(resources.getString(R.string.backup_unwritable))
                    data.fill(0)
                }.onSuccess { onMessage(resources.getString(R.string.item_saved_file, attachment.name)) }.onFailure { onMessage(describe(context, it)) }
            }
        }
    }
    val attach = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            attaching = true
            scope.launch(Dispatchers.Main.immediate) {
                runCatching {
                    val (shown, size) = context.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                        val nameColumn = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
                        val sizeColumn = cursor.getColumnIndex(android.provider.OpenableColumns.SIZE)
                        if (!cursor.moveToFirst()) null else
                            (if (nameColumn >= 0) cursor.getString(nameColumn) else null) to (if (sizeColumn >= 0 && !cursor.isNull(sizeColumn)) cursor.getLong(sizeColumn) else null)
                    } ?: (null to null)
                    if (size != null && size > MAX_ATTACHMENT_BYTES) throw IllegalArgumentException(resources.getString(R.string.item_file_limit))
                    val data = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
                    if (data.size > MAX_ATTACHMENT_BYTES) {
                        data.fill(0)
                        throw IllegalArgumentException(resources.getString(R.string.item_file_limit))
                    }
                    val name = shown ?: "file"
                    vault.attach(id, name, data)
                    data.fill(0)
                    item = vault.item(id)
                    name
                }.onSuccess { onMessage(resources.getString(R.string.item_attached_file, it)) }.onFailure { onMessage(describe(context, it)) }
                attaching = false
            }
        }
    }

    fun markTask(task: MarkdownItem, done: Boolean) {
        val loaded = item ?: return
        if (marking) return
        marking = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                vault.markTask(id, loaded.revision, task.line, done)
                vault.item(id)
            }.onSuccess { fresh ->
                item = fresh
                val name = plainSpans(task.spans).trim().let {
                    if (it.codePointCount(0, it.length) > TASK_NAME_LENGTH) it.substring(0, it.offsetByCodePoints(0, TASK_NAME_LENGTH - 1)).trimEnd() + "\u2026" else it
                }
                val text = when {
                    name.isEmpty() -> resources.getString(if (done) R.string.markdown_task_done_unnamed else R.string.markdown_task_open_unnamed)
                    else -> resources.getString(if (done) R.string.markdown_task_done else R.string.markdown_task_open, name)
                }
                onUndoable(text) {
                    vault.markTask(id, fresh.revision, task.line, !done)
                    item = vault.item(id)
                }
            }.onFailure { failure ->
                runCatching { vault.item(id) }.onSuccess { item = it }
                onMessage(describe(context, failure))
            }
            marking = false
        }
    }

    fun copy(label: String, value: String, sensitive: Boolean) {
        view.performHapticFeedback(android.view.HapticFeedbackConstants.CONFIRM)
        Clipboard.copy(context, value, sensitive)
        vault.markUsed(id)
        onMessage(Clipboard.copied(context, label, sensitive))
    }

    val current = item
    if (current == null) {
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
            }
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(Modifier.size(28.dp), color = Palette.accent, strokeWidth = 2.dp)
            }
        }
        return
    }
    val kind = current.entry.kind
    val values = current.fields.associateBy { it.name }
    val ordered = fieldsOf(kind, current.entry.tags).mapNotNull { spec -> values[spec.name]?.let { spec to it } }
        .filter { it.first.name != TOTP && it.first.name != URLS }
    val custom = current.fields.filter { field ->
        field.name != TITLE && !field.name.startsWith(PASSKEY) && kindFields.values.flatten().none { it.name == field.name }
    }
    val urls = current.entry.urls.filter { Search.app(it) == null }
    val apps = current.entry.urls.mapNotNull(Search::app).filterNot { Tag.WIFI in current.entry.tags && it == Networks.SETTINGS }
    val network = Networks.named(current.entry).takeIf { Tag.WIFI in current.entry.tags }
    val card = kind == Kind.CARD && values[CARD_NUMBER] != null
    val noteMarkdown = kind == Kind.NOTE && !values[NOTES]?.value.isNullOrBlank() && current.markdown
    val noteProtected = kind == Kind.NOTE && values[NOTES]?.protected == true
    val billing = ordered.filter { it.first.name in BILLING_FIELDS }
    val listed = (if (card) ordered.filter { it.first.name !in CARD_FIELDS } else ordered.filter { !(noteMarkdown && it.first.name == NOTES) })
        .filter { it.first.name !in BILLING_FIELDS }
    val labels = ordered.associate { (spec, _) -> spec.name to stringResource(spec.label) }
    val bare = !card && billing.isEmpty() && listed.isEmpty() && values[TOTP]?.value.isNullOrEmpty() && !noteMarkdown && current.entry.passkeys.isEmpty() &&
        network == null && urls.isEmpty() && apps.isEmpty() && custom.isEmpty() && current.attachments.isEmpty()

    @Composable
    fun FieldRows(rows: List<Pair<FieldSpec, Field>>) {
        rows.forEachIndexed { index, (spec, field) ->
            if (index > 0) Divider()
            val label = stringResource(spec.label)
            FieldRow(
                label = label,
                value = shownValue(spec.name, field.value),
                protected = field.protected,
                monospace = spec.monospace,
                onCopy = { copy(label, field.value, field.protected) },
                modifier = Modifier.testTag("field:${spec.name}"),
                masked = maskedValue(spec.name, field.value),
            )
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(bottom = 32.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.item_back), onBack, tag = "back")
            Spacer(Modifier.weight(1f))
            IconAction(Icons.Rounded.Edit, stringResource(R.string.item_edit), onEdit, tint = Palette.accent, tag = "edit")
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Row(Modifier.padding(top = 4.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Avatar(current.entry.title, size = 64.dp, websites = current.entry.urls, retryIcon = true)
                Spacer(Modifier.width(16.dp))
                Column {
                    Text(current.entry.title.ifBlank { stringResource(R.string.item_untitled) }, style = MaterialTheme.typography.headlineMedium, color = Palette.text, modifier = Modifier.testTag("title"))
                    Text(
                        listOfNotNull(kindNames[kind]?.let { stringResource(it) }, current.entry.groupName ?: stringResource(R.string.entry_general)).joinToString("  ·  "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                    if (current.entry.tags.isNotEmpty()) {
                        Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            current.entry.tags.forEach { TagLabel(it) }
                        }
                    }
                }
            }
            if (bare) {
                Column(Modifier.testTag("bareEntry")) {
                    Text(stringResource(R.string.item_bare), style = MaterialTheme.typography.bodyLarge, color = Palette.muted)
                    QuietButton(stringResource(R.string.item_bare_add), onClick = onEdit, flush = true, tag = "bareEntryEdit")
                }
            }
            if (card) {
                val cardValues = CARD_FIELDS.mapNotNull { name -> values[name]?.let { name to it.value } }.toMap()
                val copyCard = { name: String, value: String -> copy(labels[name] ?: name, value, values[name]?.protected == true) }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Pill(stringResource(R.string.card_view), pages.currentPage == 0, { scope.launch { pages.animateScrollToPage(0) } }, tag = "cardView")
                    Pill(stringResource(R.string.card_details), pages.currentPage == 1, { scope.launch { pages.animateScrollToPage(1) } }, tag = "detailsView")
                }
                HorizontalPager(pages, verticalAlignment = Alignment.Top, pageSpacing = 20.dp) { page ->
                    if (page == 0) {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            BankCard(current.entry.title, current.entry.urls, cardValues, back, onTurn = { back = !back }, onCopy = copyCard)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Pill(stringResource(if (back) R.string.card_show_front else R.string.card_show_back), false, { back = !back }, tag = "cardTurn")
                                cardValues[CARD_CVV]?.let { cvv -> Pill(stringResource(R.string.card_copy_cvv), false, { copyCard(CARD_CVV, cvv) }, tag = "copyCvv") }
                                cardValues[CARD_PIN]?.let { pin -> Pill(stringResource(R.string.card_copy_pin), false, { copyCard(CARD_PIN, pin) }, tag = "copyPin") }
                            }
                            Text(stringResource(R.string.card_tap_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.padding(start = 4.dp))
                        }
                    } else {
                        Panel { Column { FieldRows(ordered.filter { it.first.name in CARD_FIELDS }) } }
                    }
                }
            }
            if (billing.isNotEmpty()) {
                Column(Modifier.testTag("billing")) {
                    SectionLabel(stringResource(R.string.field_billing_address))
                    Panel { Column { FieldRows(billing) } }
                }
            }
            if (listed.isNotEmpty() || code != null || totpBroken) {
                Panel {
                    Column {
                        FieldRows(listed)
                        code?.let { totp ->
                            if (listed.isNotEmpty()) Divider()
                            TotpRow(totp) { copy(resources.getString(R.string.item_one_time_code), totp.code, true) }
                        }
                        if (code == null && totpBroken) {
                            if (listed.isNotEmpty()) Divider()
                            FieldRow(stringResource(R.string.item_one_time_code), stringResource(R.string.item_totp_broken), protected = false, onCopy = null, modifier = Modifier.testTag("totpBroken"))
                        }
                    }
                }
            }
            if (noteMarkdown) {
                MarkdownNoteCard(
                    raw = values[NOTES]?.value.orEmpty(),
                    sensitive = noteProtected,
                    revealed = noteRevealed,
                    onReveal = { noteRevealed = !noteRevealed },
                    onCopy = ::copy,
                    onLink = { pendingLink = it },
                    onTask = ::markTask,
                )
            }
            current.entry.passkeys.forEachIndexed { index, kept ->
                val suffix = if (index == 0) "" else ":$index"
                val open = passkeyOpen == kept.credentialId
                val name = kept.userName.takeIf { it.isNotEmpty() }
                Panel(Modifier.testTag("field:passkey$suffix")) {
                    Column {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable { passkeyOpen = if (open) null else kept.credentialId }
                                .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp)
                                .testTag("passkeyToggle$suffix"),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(Icons.Rounded.Key, contentDescription = null, tint = Palette.accent, modifier = Modifier.size(20.dp))
                            Spacer(Modifier.width(14.dp))
                            Column(Modifier.weight(1f)) {
                                Text(kept.label.trim().ifEmpty { stringResource(R.string.item_passkey) }, style = MaterialTheme.typography.labelMedium, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(listOfNotNull(kept.rp, name).joinToString("  ·  "), style = MaterialTheme.typography.bodyLarge, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            Icon(if (open) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, contentDescription = null, tint = Palette.muted)
                        }
                        AnimatedVisibility(open, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                            Column {
                                val added = stringResource(if (kept.updated) R.string.item_passkey_updated else R.string.item_passkey_added, Passkeys.day(kept.added.toLong()))
                                val step = if (kept.discoverable) null else stringResource(R.string.item_passkey_second_step)
                                listOfNotNull(step, added.takeIf { kept.added > 0u }).joinToString("  ·  ").takeIf { it.isNotEmpty() }?.let { line ->
                                    Divider()
                                    Text(
                                        line,
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = Palette.muted,
                                        modifier = Modifier.padding(start = 18.dp, end = 16.dp, top = 12.dp, bottom = 12.dp).testTag("passkeyAdded$suffix"),
                                    )
                                }
                                name?.let {
                                    Divider()
                                    val label = stringResource(R.string.item_passkey_user)
                                    FieldRow(label, it, protected = false, onCopy = { copy(label, it, false) })
                                }
                                Divider()
                                val idLabel = stringResource(R.string.item_passkey_id)
                                FieldRow(idLabel, kept.credentialId, protected = false, monospace = true, onCopy = { copy(idLabel, kept.credentialId, false) })
                                Divider()
                                FlowRow(Modifier.padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)) {
                                    QuietButton(stringResource(R.string.item_passkey_name), onClick = { naming = kept }, tag = "namePasskey$suffix")
                                    QuietButton(stringResource(R.string.item_passkey_export), onClick = { exporting = kept.credentialId }, color = Palette.warning, tag = "exportPasskey$suffix")
                                    QuietButton(stringResource(R.string.item_passkey_remove), onClick = { unkeying = kept }, color = Palette.danger, tag = "removePasskey$suffix")
                                }
                            }
                        }
                    }
                }
            }
            if (network != null) {
                Text(
                    stringResource(R.string.item_share_network),
                    style = MaterialTheme.typography.labelLarge,
                    color = Palette.accent,
                    modifier = Modifier
                        .clickable(role = Role.Button, onClick = { sharing = true })
                        .padding(vertical = 8.dp)
                        .testTag("shareNetwork"),
                )
            }
            if (urls.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.field_websites))
                    Panel {
                        Column {
                            urls.forEachIndexed { index, url ->
                                if (index > 0) Divider()
                                FieldRow(
                                    label = (if ("://" in url) url else "https://$url").toUri().host ?: url,
                                    value = url,
                                    protected = false,
                                    onCopy = { copy(resources.getString(R.string.item_website), url, false) },
                                    onClick = {
                                        val target = if ("://" in url) url else "https://$url"
                                        val app = TesseraApplication.of(context)
                                        app.expectingReturn = true
                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, target.toUri())) }.onFailure {
                                            app.expectingReturn = false
                                            onMessage(resources.getString(R.string.item_no_app_for_link, target))
                                        }
                                    },
                                    trailing = { Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = Palette.faint, modifier = Modifier.padding(end = 12.dp).size(18.dp)) },
                                )
                            }
                        }
                    }
                }
            }
            if (apps.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.item_apps))
                    Panel {
                        Column {
                            apps.forEachIndexed { index, app ->
                                if (index > 0) Divider()
                                AppRow(
                                    packageName = app,
                                    onNotInstalled = { name -> onMessage(resources.getString(R.string.item_app_not_installed, name)) },
                                )
                            }
                        }
                    }
                }
            }
            if (custom.isNotEmpty()) {
                Column {
                    SectionLabel(stringResource(R.string.item_more))
                    Panel {
                        Column {
                            custom.forEachIndexed { index, field ->
                                if (index > 0) Divider()
                                val name = label(context, field.name, kind)
                                FieldRow(name, field.value, field.protected, onCopy = { copy(name, field.value, field.protected) })
                            }
                        }
                    }
                }
            }
            if (Features.FILES) {
                Column {
                    SectionLabel(stringResource(R.string.item_files))
                    Panel {
                        Column {
                            current.attachments.forEach { file ->
                                FieldRow(
                                    label = file.name,
                                    value = formatSize(context, file.size),
                                    protected = false,
                                    onCopy = null,
                                    onClick = {
                                        saving = file
                                        TesseraApplication.of(context).expectingReturn = true
                                        save.launch(file.name)
                                    },
                                    modifier = Modifier.testTag("file:${file.name}"),
                                    trailing = {
                                        IconAction(Icons.Rounded.Download, stringResource(R.string.item_save_file, file.name), onClick = {
                                            saving = file
                                            TesseraApplication.of(context).expectingReturn = true
                                            save.launch(file.name)
                                        }, tint = Palette.accent)
                                        IconAction(Icons.Rounded.DeleteOutline, stringResource(R.string.entry_remove_named, file.name), onClick = { removing = file }, tint = Palette.muted, tag = "removeFile:${file.name}")
                                    },
                                )
                                Divider()
                            }
                            Row(
                                Modifier.fillMaxWidth().clickable(enabled = !attaching) {
                                    TesseraApplication.of(context).expectingReturn = true
                                    attach.launch(arrayOf("*/*"))
                                }.padding(18.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                if (attaching) {
                                    CircularProgressIndicator(modifier = Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                                } else {
                                    Icon(Icons.Rounded.AttachFile, contentDescription = null, tint = Palette.accent)
                                }
                                Spacer(Modifier.width(10.dp))
                                Text(if (attaching) stringResource(R.string.item_attaching) else stringResource(R.string.item_attach_file), color = Palette.accent, style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    }
                }
            }
            Text(
                stringResource(R.string.item_edited_ago, ago(context, current.entry.modified.toLong(), now)),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.faint,
            )
            if (current.history > 0u) {
                Text(
                    stringResource(R.string.item_history, current.history.toInt()),
                    style = MaterialTheme.typography.labelLarge,
                    color = Palette.accent,
                    modifier = Modifier
                        .clickable(role = Role.Button, onClick = onHistory)
                        .padding(vertical = 8.dp)
                        .testTag("history"),
                )
            }
        }
    }

    MarkdownLinkDialog(
        pendingLink,
        onDismiss = { pendingLink = null },
        onOpen = { url ->
            if (!openWebLink(context, url)) onMessage(resources.getString(R.string.item_no_app_for_link, url))
        },
        onCopy = { target ->
            Clipboard.copy(context, target, noteProtected)
            onMessage(Clipboard.copied(context, resources.getString(R.string.markdown_link_title), noteProtected))
        },
    )

    removing?.let { file ->
        Ungated {
            AlertDialog(
                onDismissRequest = { removing = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_remove_file_question, file.name)) },
                text = { Text(stringResource(R.string.item_remove_file_explanation), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        removing = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching {
                                vault.detach(id, file.id)
                                item = vault.item(id)
                            }.onSuccess { onMessage(resources.getString(R.string.item_removed_file, file.name)) }.onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRemoveFile")) { Text(stringResource(R.string.entry_remove), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { removing = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }

    if (sharing && network != null) {
        ShareNetwork(network, values[PASSWORD]?.value, onDismiss = { sharing = false })
    }
    naming?.let { kept ->
        PasskeyNameDialog(
            kept.label,
            onDismiss = { naming = null },
            onSave = { label ->
                naming = null
                scope.launch(Dispatchers.Main.immediate) {
                    runCatching {
                        vault.namePasskey(id, kept.credentialId, label)
                        item = vault.item(id)
                    }.onSuccess {
                        onMessage(if (label.isBlank()) resources.getString(R.string.item_passkey_unnamed) else resources.getString(R.string.item_passkey_named, label.trim()))
                    }.onFailure { onMessage(describe(context, it)) }
                }
            },
        )
    }
    unkeying?.let { kept ->
        Ungated {
            AlertDialog(
                onDismissRequest = { unkeying = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.item_passkey_remove_question)) },
                text = { Text(stringResource(R.string.item_passkey_remove_explanation, kept.rp), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        unkeying = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching {
                                vault.removePasskey(id, kept.credentialId)
                                item = vault.item(id)
                            }.onSuccess { onMessage(resources.getString(R.string.item_passkey_removed, kept.rp)) }.onFailure { onMessage(describe(context, it)) }
                        }
                    }, modifier = Modifier.testTag("confirmRemovePasskey")) { Text(stringResource(R.string.entry_remove), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { unkeying = null }) { Text(stringResource(R.string.entry_cancel)) } },
            )
        }
    }
    exporting?.let { credential ->
        PasswordDialog(
            title = stringResource(R.string.passkey_export_title),
            text = stringResource(R.string.passkey_export_text),
            action = stringResource(R.string.passkey_export_action),
            busyAction = stringResource(R.string.passkey_export_busy),
            tag = "exportPasskey",
            run = { password -> vault.exportPasskey(id, credential, password) },
            onDone = { file ->
                exporting = null
                if (file != null) {
                    exported = file
                    savePasskey.launch(current.entry.title.replace(Regex("""[^\p{L}\p{N} ._-]"""), "_").ifBlank { "passkey" } + ".passkey")
                }
            },
        )
    }
}

@Composable
private fun PasskeyNameDialog(current: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var label by remember { mutableStateOf(current) }
    val changed = label.trim() != current.trim()
    Ungated {
        AlertDialog(
            onDismissRequest = onDismiss,
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.item_passkey_name_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.item_passkey_name_explanation), color = Palette.muted)
                    TesseraTextField(label, { label = it }, stringResource(R.string.item_passkey_name), capitalize = true, imeAction = ImeAction.Done, onDone = { if (changed) onSave(label) }, tag = "passkeyName")
                }
            },
            confirmButton = { TextButton(enabled = changed, onClick = { onSave(label) }, modifier = Modifier.testTag("savePasskeyName")) { Text(stringResource(R.string.settings_save)) } },
            dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.entry_cancel)) } },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ShareNetwork(network: String, password: String?, onDismiss: () -> Unit) {
    val window = LocalActivity.current?.window
    DisposableEffect(window) {
        if (window == null) return@DisposableEffect onDispose {}
        val brightness = window.attributes.screenBrightness
        window.attributes = window.attributes.apply { screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL }
        onDispose { window.attributes = window.attributes.apply { screenBrightness = brightness } }
    }
    Ungated {
        ModalBottomSheet(
            onDismissRequest = onDismiss,
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        ) {
            Column(
                Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(R.string.item_share_network),
                        style = MaterialTheme.typography.titleLarge,
                        color = Palette.text,
                        modifier = Modifier.weight(1f),
                    )
                    IconAction(Icons.Rounded.Close, stringResource(R.string.settings_close), onDismiss, tint = Palette.muted, tag = "closeNetworkShare")
                }
                Text(
                    network,
                    style = MaterialTheme.typography.headlineMedium,
                    color = Palette.text,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 8.dp).testTag("networkName"),
                )
                BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    val side = minOf(maxWidth, 300.dp)
                    QrCode(wifiQrPayload(network, password.orEmpty()), stringResource(R.string.item_share_network), modifier = Modifier.padding(vertical = 8.dp).size(side), tag = "networkCode")
                }
                Text(
                    stringResource(R.string.item_share_network_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(horizontal = 12.dp),
                )
            }
        }
    }
}

@Composable
private fun AppRow(packageName: String, onNotInstalled: (String) -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    var resolved by remember(packageName) { mutableStateOf<Apps.Resolved?>(null) }
    LaunchedEffect(packageName) {
        resolved = runCatching { Apps.resolve(context, packageName, vault) }.getOrNull()
    }
    val name = resolved?.name ?: Matcher.title(context, Target(null, packageName))
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable {
                val launch = context.packageManager.getLaunchIntentForPackage(packageName)
                if (launch == null) {
                    onNotInstalled(name)
                } else {
                    TesseraApplication.of(context).expectingReturn = true
                    context.startActivity(launch)
                }
            }
            .padding(start = 18.dp, end = 6.dp, top = 12.dp, bottom = 12.dp)
            .testTag("app:$packageName"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tile(name, resolved?.icon, 34.dp, Modifier.testTag("appIcon:$packageName"))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                name,
                style = MaterialTheme.typography.bodyLarge,
                color = Palette.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("appName:$packageName"),
            )
            Text(
                packageName,
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("appPackage:$packageName"),
            )
        }
        Icon(
            Icons.AutoMirrored.Rounded.OpenInNew,
            contentDescription = null,
            tint = Palette.faint,
            modifier = Modifier.padding(end = 12.dp).size(18.dp),
        )
    }
}

@Composable
private fun TotpRow(code: Code, onCopy: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onCopy).padding(start = 18.dp, end = 6.dp, top = 14.dp, bottom = 14.dp).testTag("totp"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.item_one_time_code), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
            Spacer(Modifier.height(4.dp))
            Text(
                spacedCode(code.code),
                fontFamily = Mono,
                fontSize = 26.sp,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                modifier = Modifier.testTag("totpCode"),
            )
        }
        Countdown(code.remaining.toLong(), code.period.toLong(), size = 34.dp, modifier = Modifier.testTag("totpCountdown"))
        CopyButton(stringResource(R.string.field_copy_named, stringResource(R.string.item_one_time_code)), onCopy)
    }
}

private const val MAX_ATTACHMENT_BYTES = 10L * 1024 * 1024

private fun formatSize(context: Context, bytes: ULong): String = when {
    bytes < 1024u -> context.getString(R.string.item_size_bytes, bytes.toLong())
    bytes < 1_048_576u -> context.getString(R.string.item_size_kib, bytes.toDouble() / 1024)
    else -> context.getString(R.string.item_size_mib, bytes.toDouble() / 1_048_576)
}

private const val TASK_NAME_LENGTH = 40

@Composable
internal fun MarkdownNoteCard(
    raw: String,
    sensitive: Boolean,
    revealed: Boolean,
    onReveal: () -> Unit,
    onCopy: (String, String, Boolean) -> Unit,
    onLink: (String) -> Unit,
    onTask: ((MarkdownItem, Boolean) -> Unit)?,
    modifier: Modifier = Modifier,
    tint: Color? = null,
    badge: String? = null,
) {
    val resources = LocalResources.current
    val noteLabel = resources.getString(R.string.field_note)
    val visible = !sensitive || revealed
    Panel(modifier.testTag("noteMarkdown")) {
        Column(if (tint != null) Modifier.background(tint) else Modifier) {
            Row(
                Modifier.fillMaxWidth().padding(start = 18.dp, end = 6.dp, top = 12.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(noteLabel, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                if (badge != null) {
                    Spacer(Modifier.width(8.dp))
                    Text(badge, style = MaterialTheme.typography.labelSmall, color = Palette.accent, modifier = Modifier.testTag("fieldBadge"))
                }
                Spacer(Modifier.weight(1f))
                if (sensitive) {
                    IconButton(onClick = onReveal, modifier = Modifier.testTag("noteMarkdownReveal")) {
                        Icon(
                            if (visible) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                            contentDescription = if (visible) stringResource(R.string.field_hide_named, noteLabel) else stringResource(R.string.field_show_named, noteLabel),
                            tint = Palette.muted,
                        )
                    }
                }
                CopyButton(stringResource(R.string.field_copy_named, noteLabel), { onCopy(noteLabel, markdownPlainText(raw), sensitive) }, tag = "mdCopyIcon")
            }
            if (!visible) {
                Text(
                    "••••••••••••",
                    style = MaterialTheme.typography.bodyLarge,
                    color = Palette.text,
                    modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 16.dp).testTag("noteMarkdownMasked"),
                )
            } else {
                MarkdownView(
                    raw,
                    onLink = onLink,
                    modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 14.dp),
                    onTask = onTask,
                )
            }
            if (markdownTooLarge(raw)) {
                Text(
                    stringResource(R.string.markdown_plain_too_large),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 12.dp).testTag("mdTooLarge"),
                )
            }
            Divider()
            FlowRow(
                Modifier.padding(start = 4.dp, end = 4.dp, top = 2.dp, bottom = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                QuietButton(
                    stringResource(R.string.markdown_copy_formatted),
                    onClick = { onCopy(resources.getString(R.string.markdown_rendered_note), markdownPlainText(raw), sensitive) },
                    tag = "mdCopyRendered",
                )
                QuietButton(
                    stringResource(R.string.markdown_copy),
                    onClick = { onCopy(noteLabel, raw, sensitive) },
                    tag = "mdCopyRaw",
                )
            }
        }
    }
}
