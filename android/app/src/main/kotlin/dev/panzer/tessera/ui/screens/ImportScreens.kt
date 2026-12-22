package dev.panzer.tessera.ui.screens

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.res.painterResource
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.BrowserDetection
import dev.panzer.tessera.data.SourceLogos
import dev.panzer.tessera.data.AppIcons
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.EntryLines
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SearchField
import dev.panzer.tessera.ui.components.SelectionMark
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Tile
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.label
import uniffi.tessera.Kind
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.ExportedFile
import uniffi.tessera.ImportFormat
import uniffi.tessera.ConflictChoice
import uniffi.tessera.ImportChoices
import uniffi.tessera.ImportPreview
import uniffi.tessera.ImportExisting
import uniffi.tessera.ImportField
import uniffi.tessera.ImportRow
import uniffi.tessera.ImportRowDetails
import uniffi.tessera.ImportRowStatus
import uniffi.tessera.ImportVersion
import uniffi.tessera.Placement
import uniffi.tessera.TesseraException
import uniffi.tessera.maskedValue
import uniffi.tessera.shownValue

class PickedFile(val uri: Uri, val name: String, val data: ByteArray)

fun sourceTitleKey(key: String): Int = when (key) {
    "import_source_keepassxc" -> R.string.import_source_keepassxc
    "import_source_onepassword" -> R.string.import_source_onepassword
    "import_source_bitwarden" -> R.string.import_source_bitwarden
    "import_source_chrome" -> R.string.import_source_chrome
    "import_source_chromium" -> R.string.import_source_chromium
    "import_source_firefox" -> R.string.import_source_firefox
    "import_source_librewolf" -> R.string.import_source_librewolf
    "import_source_brave" -> R.string.import_source_brave
    "import_source_vivaldi" -> R.string.import_source_vivaldi
    "import_source_edge" -> R.string.import_source_edge
    "import_source_opera" -> R.string.import_source_opera
    "import_source_samsung_internet" -> R.string.import_source_samsung_internet
    "import_source_duckduckgo" -> R.string.import_source_duckduckgo
    "import_source_vanadium" -> R.string.import_source_vanadium
    "import_source_apple" -> R.string.import_source_apple
    else -> R.string.import_source_tessera
}

fun sourceHelpKey(key: String): Int = when (key) {
    "import_source_keepassxc_subtitle" -> R.string.import_source_keepassxc_subtitle
    "import_source_onepassword_subtitle" -> R.string.import_source_onepassword_subtitle
    "import_source_bitwarden_subtitle" -> R.string.import_source_bitwarden_subtitle
    "import_source_chrome_subtitle" -> R.string.import_source_chrome_subtitle
    "import_source_chromium_subtitle" -> R.string.import_source_chromium_subtitle
    "import_source_firefox_subtitle" -> R.string.import_source_firefox_subtitle
    "import_source_librewolf_subtitle" -> R.string.import_source_librewolf_subtitle
    "import_source_brave_subtitle" -> R.string.import_source_brave_subtitle
    "import_source_vivaldi_subtitle" -> R.string.import_source_vivaldi_subtitle
    "import_source_edge_subtitle" -> R.string.import_source_edge_subtitle
    "import_source_opera_subtitle" -> R.string.import_source_opera_subtitle
    "import_source_samsung_internet_subtitle" -> R.string.import_source_samsung_internet_subtitle
    "import_source_duckduckgo_subtitle" -> R.string.import_source_duckduckgo_subtitle
    "import_source_vanadium_subtitle" -> R.string.import_source_vanadium_subtitle
    "import_source_apple_subtitle" -> R.string.import_source_apple_subtitle
    else -> R.string.import_source_tessera_subtitle
}

fun sourcePickKey(id: String): Int = when (id) {
    "keepassxc" -> R.string.import_pick_keepassxc
    "1password", "onepassword" -> R.string.import_pick_onepassword
    "bitwarden" -> R.string.import_pick_bitwarden
    "chrome" -> R.string.import_pick_chrome
    "firefox" -> R.string.import_pick_firefox
    "apple" -> R.string.import_pick_apple
    else -> if (BrowserDetection.isBrowserId(id)) R.string.import_pick_browser else R.string.import_pick_tessera
}

fun sourceWrongKey(id: String): Int = when (id) {
    "keepassxc" -> R.string.import_wrong_source_keepassxc
    "1password", "onepassword" -> R.string.import_wrong_source_onepassword
    "bitwarden" -> R.string.import_wrong_source_bitwarden
    "chrome" -> R.string.import_wrong_source_chrome
    "firefox" -> R.string.import_wrong_source_firefox
    "apple" -> R.string.import_wrong_source_apple
    else -> if (BrowserDetection.isBrowserId(id)) R.string.import_wrong_source_browser else R.string.import_wrong_source_tessera
}

fun browserKeyOf(id: String): String = id.removeSuffix("-device").takeIf { BrowserDetection.isBrowserId(it) }.orEmpty()

fun browserTitle(id: String): String = when (browserKeyOf(id)) {
    "chrome" -> "Chrome"
    "chromium" -> "Chromium"
    "firefox" -> "Firefox"
    "librewolf" -> "LibreWolf"
    "brave" -> "Brave"
    "vivaldi" -> "Vivaldi"
    "edge" -> "Edge"
    "opera" -> "Opera"
    "samsung-internet" -> "Samsung Internet"
    "duckduckgo" -> "DuckDuckGo"
    "vanadium" -> "Vanadium"
    else -> ""
}

@Composable
private fun ImportSourceLogo(info: uniffi.tessera.ImportSourceInfo) {
    val context = LocalContext.current
    val title = stringResource(sourceTitleKey(info.titleKey))
    val browserId = browserKeyOf(info.id)
    var appIcon by remember(info.id, info.installed) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(info.id, info.installed) {
        if (info.installed && browserId.isNotEmpty()) {
            BrowserDetection.installedPackage(context, browserId)?.let { packageName ->
                appIcon = AppIcons.icon(context, packageName)
            }
        }
    }
    val tag = sourceTag(info.id)
    val found = appIcon
    val icon = SourceLogos.icon(info.logo)
    Tile(
        title = title,
        icon = found,
        size = 32.dp,
        modifier = Modifier.testTag("sourceTile_$tag"),
        logo = true,
        painter = if (found == null && icon != null) painterResource(icon) else null,
        iconTag = if (found != null) "sourceAppIcon_$tag" else "tileIcon",
    )
}

fun sourceTag(id: String): String = when (id) {
    "tessera" -> "Tessera"
    "keepassxc" -> "Keepassxc"
    "1password", "onepassword" -> "Onepassword"
    "bitwarden" -> "Bitwarden"
    "chrome" -> "Chrome"
    "firefox" -> "Firefox"
    "apple" -> "Apple"
    "brave" -> "Brave"
    "vivaldi" -> "Vivaldi"
    "edge" -> "Edge"
    "opera" -> "Opera"
    "samsung-internet" -> "SamsungInternet"
    "duckduckgo" -> "DuckDuckGo"
    "vanadium" -> "Vanadium"
    "chromium" -> "Chromium"
    "librewolf" -> "LibreWolf"
    else -> id.replaceFirstChar { it.uppercase() }
}

fun sourceGroupName(id: String): String = when (id) {
    "keepassxc" -> "KeePassXC"
    "1password", "onepassword" -> "1Password"
    "bitwarden" -> "Bitwarden"
    "apple" -> "Apple Passwords"
    else -> browserTitle(id).ifEmpty { if (id == "tessera") "" else "KeePassXC" }
}

@Composable
private fun ImportSourcePanel(
    sources: List<uniffi.tessera.ImportSourceInfo>,
    tagPrefix: String = "source",
    onPick: (uniffi.tessera.ImportSourceInfo) -> Unit,
) {
    val installed = sources.filter { it.installed }
    val other = sources.filter { !it.installed }
    val tools = other.filter { !BrowserDetection.isBrowserId(browserKeyOf(it.id)) }
    val browsers = other.filter { BrowserDetection.isBrowserId(browserKeyOf(it.id)) }
    var browsersExpanded by remember(sources) { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (installed.isNotEmpty()) {
            Text(stringResource(R.string.import_source_installed), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
            Panel {
                Column {
                    installed.forEachIndexed { index, info ->
                        if (index > 0) Divider()
                        SettingRow(
                            stringResource(sourceTitleKey(info.titleKey)),
                            null,
                            onClick = { onPick(info) },
                            tag = "$tagPrefix${sourceTag(info.id)}",
                            leading = { ImportSourceLogo(info) },
                        )
                    }
                }
            }
            Text(stringResource(R.string.import_source_other), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
        }
        Panel {
            Column {
                tools.forEachIndexed { index, info ->
                    if (index > 0) Divider()
                    SettingRow(
                        stringResource(sourceTitleKey(info.titleKey)),
                        null,
                        onClick = { onPick(info) },
                        tag = "$tagPrefix${sourceTag(info.id)}",
                        leading = { ImportSourceLogo(info) },
                    )
                }
                if (browsers.isNotEmpty()) {
                    if (tools.isNotEmpty()) Divider()
                    SettingRow(
                        stringResource(R.string.import_source_other_browsers),
                        null,
                        onClick = { browsersExpanded = !browsersExpanded },
                        tag = "${tagPrefix}OtherBrowsers",
                        leading = {
                            Tile(
                                title = stringResource(R.string.import_source_other_browsers),
                                icon = null,
                                size = 32.dp,
                                modifier = Modifier.testTag("sourceTile_OtherBrowsers"),
                                logo = true,
                                painter = painterResource(R.drawable.ic_source_browser),
                            )
                        },
                        trailing = {
                            Icon(
                                Icons.Rounded.ExpandMore,
                                contentDescription = null,
                                tint = Palette.muted,
                                modifier = Modifier.size(24.dp).rotate(if (browsersExpanded) 0f else -90f),
                            )
                        },
                    )
                    if (browsersExpanded) {
                        browsers.forEach { info ->
                            Divider()
                            SettingRow(
                                stringResource(sourceTitleKey(info.titleKey)),
                                null,
                                onClick = { onPick(info) },
                                tag = "$tagPrefix${sourceTag(info.id)}",
                                leading = { ImportSourceLogo(info) },
                            )
                        }
                    }
                }
            }
        }
    }
}

fun sourceIcon(id: String): Int = when (id) {
    "keepassxc", "keepass" -> R.drawable.import_source_keepassxc
    "1password", "onepassword" -> R.drawable.import_source_onepassword
    "bitwarden" -> R.drawable.import_source_bitwarden
    else -> R.drawable.import_source_tessera
}

data class ImportIssue(val title: String?, val line: String, val steps: List<String> = emptyList())

class ImportStop(val issue: ImportIssue) : Exception()

private fun unsupportedIssue(context: Context, line: String = context.getString(R.string.import_error_unsupported_line)) =
    ImportIssue(context.getString(R.string.import_error_unsupported_title), line)

private fun restrictedIssue(context: Context) = ImportIssue(
    context.getString(R.string.import_error_restricted_title),
    context.getString(R.string.import_error_restricted_line),
    listOf(
        context.getString(R.string.import_error_restricted_step1),
        context.getString(R.string.import_error_restricted_step2),
        context.getString(R.string.import_error_restricted_step3),
    ),
)

private fun damagedIssue(context: Context) = ImportIssue(
    context.getString(R.string.import_error_damaged_title),
    context.getString(R.string.import_error_damaged_line),
)

private fun emptyIssue(context: Context) = ImportIssue(
    context.getString(R.string.import_error_empty_title),
    context.getString(R.string.import_error_empty_line),
)

private fun wrongPasswordIssue(context: Context) = ImportIssue(
    context.getString(R.string.import_wrong_password_title),
    context.getString(R.string.import_wrong_password_line),
)

private fun classifyFailure(context: Context, failure: Throwable): ImportIssue {
    val detail = (failure as? TesseraException.Invalid)?.detail.orEmpty()
    return when {
        detail.contains("account-restricted", ignoreCase = true) -> restrictedIssue(context)
        failure is TesseraException.Corrupt || detail.contains("not a readable", ignoreCase = true) || detail.contains("damaged", ignoreCase = true) -> damagedIssue(context)
        failure is TesseraException.WrongPassword -> wrongPasswordIssue(context)
        failure is TesseraException.Invalid -> ImportIssue(null, dev.panzer.tessera.data.CoreMessages.describe(context, detail))
        else -> ImportIssue(context.getString(R.string.import_error_generic_title), describe(context, failure))
    }
}

suspend fun readPickedFile(context: Context, uri: Uri): PickedFile = withContext(Dispatchers.IO) {
    val resolver = context.contentResolver
    val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "file"
    val data = resolver.openInputStream(uri)?.use { it.readBytes() } ?: throw NotABackup(context.getString(R.string.backup_unreadable))
    PickedFile(uri, name, data)
}

private fun sourceMatches(sources: List<uniffi.tessera.ImportSourceInfo>, source: String, format: ImportFormat): Boolean =
    sources.firstOrNull { it.id == source }?.formats?.contains(format) == true

private enum class ImportStep { Source, Pick, Credentials, Preview, Placement, Summary }

fun previewSummary(context: Context, preview: ImportPreview): List<String> {
    val logins = if (preview.passkeys > preview.logins) 0u else preview.logins - preview.passkeys
    return listOfNotNull(
        logins.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_logins, it.toInt(), it.toInt()) },
        preview.notes.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_notes, it.toInt(), it.toInt()) },
        preview.cards.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_cards, it.toInt(), it.toInt()) },
        preview.ssh.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_ssh, it.toInt(), it.toInt()) },
        preview.passkeys.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_count_passkeys, it.toInt(), it.toInt()) },
    )
}

fun skipReason(context: Context, reason: String): String = when (reason) {
    "recycle-bin" -> context.getString(R.string.import_skipped_recycle)
    "passkey" -> context.getString(R.string.import_skipped_passkey)
    "too-large" -> context.getString(R.string.import_skipped_too_large)
    "ssh" -> context.getString(R.string.import_skipped_ssh)
    else -> reason
}

fun warningText(context: Context, kind: String): String = when (kind) {
    "expired" -> context.getString(R.string.import_warning_expired)
    "totp" -> context.getString(R.string.import_warning_totp)
    "lost-tags" -> context.getString(R.string.import_warning_tags)
    "lost-history" -> context.getString(R.string.import_warning_history)
    "lost-attachments" -> context.getString(R.string.import_warning_attachments)
    "lost-icons" -> context.getString(R.string.import_warning_icons)
    "lost-favorites" -> context.getString(R.string.import_warning_favorites)
    "lost-passkeys" -> context.getString(R.string.import_warning_passkeys)
    "too-large" -> context.getString(R.string.import_warning_too_large)
    else -> kind
}

fun importResultLine(context: Context, result: uniffi.tessera.FileImportResult): String {
    val total = result.added + result.replaced + result.copied + result.updated
    return if (total == 0u) context.getString(R.string.import_nothing)
    else context.resources.getQuantityString(R.plurals.import_result_entries, total.toInt(), total.toInt())
}

fun importGroupsLine(context: Context, result: uniffi.tessera.FileImportResult): String? =
    result.groups.takeIf { it > 0u }?.let {
        context.resources.getQuantityString(R.plurals.settings_groups_count, it.toInt(), it.toInt())
    }

fun importHealthCounts(context: Context, result: uniffi.tessera.FileImportResult): String? {
    val parts = listOfNotNull(
        result.weak.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_health_weak, it.toInt(), it.toInt()) },
        result.reused.takeIf { it > 0u }?.let { context.resources.getQuantityString(R.plurals.import_health_reused, it.toInt(), it.toInt()) },
    )
    if (parts.isEmpty()) return null
    return parts.joinToString(" · ")
}

@Composable
fun ImportFlowScreen(
    initialSource: String? = null,
    initialFile: Uri? = null,
    skipPlacement: Boolean = false,
    onBack: () -> Unit,
    onDone: (groupId: String?) -> Unit,
    onHealth: () -> Unit = {},
    onMessage: (String) -> Unit = {},
) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    val sources = remember { app.vault.importSources(BrowserDetection.installedIds(context)) }
    var source by remember { mutableStateOf(initialSource) }
    var step by remember { mutableStateOf(if (initialSource == null && initialFile == null) ImportStep.Source else ImportStep.Pick) }
    var file by remember { mutableStateOf<PickedFile?>(null) }
    var format by remember { mutableStateOf<ImportFormat?>(null) }
    var password by remember { mutableStateOf("") }
    var keyFile by remember { mutableStateOf<ByteArray?>(null) }
    var keyFileName by remember { mutableStateOf<String?>(null) }
    var preview by remember { mutableStateOf<ImportPreview?>(null) }
    var selectedKeys by remember { mutableStateOf<Set<String>>(emptySet()) }
    var conflictChoices by remember { mutableStateOf<Map<String, ConflictChoice>>(emptyMap()) }
    var defaultConflict by remember { mutableStateOf(ConflictChoice.KEEP_BOTH) }
    var query by remember { mutableStateOf("") }
    var placementGroup by remember { mutableStateOf("KeePassXC") }
    var placeGroup by remember { mutableStateOf(true) }
    var placeFolders by remember { mutableStateOf(false) }
    var placeNone by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<uniffi.tessera.FileImportResult?>(null) }
    var deleteCandidate by remember { mutableStateOf<PickedFile?>(null) }
    var busy by remember { mutableStateOf(false) }
    var issue by remember { mutableStateOf<ImportIssue?>(null) }
    var keyHint by remember { mutableStateOf(false) }
    var previewing by remember { mutableStateOf<ImportRow?>(null) }
    var previewDetails by remember { mutableStateOf<ImportRowDetails?>(null) }
    var previewLoading by remember { mutableStateOf(false) }

    DisposableEffect(Unit) {
        onDispose {
            file?.data?.fill(0)
            keyFile?.fill(0)
        }
    }

    fun applyPreview(data: ImportPreview) {
        if (data.rows.isEmpty()) {
            issue = emptyIssue(context)
            preview = null
            step = ImportStep.Pick
            return
        }
        issue = null
        preview = data
        selectedKeys = data.rows.filter { it.checkedByDefault }.map { it.key }.toSet()
        conflictChoices = emptyMap()
        defaultConflict = ConflictChoice.KEEP_BOTH
        query = ""
        step = ImportStep.Preview
    }

    fun stopOn(failure: Throwable) {
        issue = (failure as? ImportStop)?.issue ?: classifyFailure(context, failure)
        step = ImportStep.Pick
    }

    suspend fun prepareFile(picked: PickedFile, chosenSource: String?) {
        val detected = app.vault.detectFormat(picked.name, picked.data)
            ?: throw ImportStop(unsupportedIssue(context))
        val sourceId = chosenSource ?: sources.firstOrNull { it.formats.contains(detected) }?.id
            ?: throw ImportStop(unsupportedIssue(context))
        if (!sourceMatches(sources, sourceId, detected)) {
            throw ImportStop(unsupportedIssue(context, context.getString(sourceWrongKey(sourceId))))
        }
        file?.data?.fill(0)
        file = picked
        source = sourceId
        format = detected
        password = ""
        keyFile?.fill(0)
        keyFile = null
        keyFileName = null
        preview = null
        issue = null
        keyHint = false
        if (app.vault.needsPassword(detected)) {
            step = ImportStep.Credentials
        } else {
            busy = true
            try {
                val data = app.vault.previewImport(detected, picked.data, null, null)
                applyPreview(data)
            } catch (failure: Throwable) {
                stopOn(failure)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(initialFile) {
        if (initialFile != null && file == null) {
            issue = null
            runCatching {
                val picked = readPickedFile(context, initialFile)
                prepareFile(picked, initialSource)
            }.onFailure {
                issue = (it as? ImportStop)?.issue ?: classifyFailure(context, it)
                if (source == null) step = ImportStep.Source
            }
        }
    }

    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        issue = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val picked = readPickedFile(context, uri)
                prepareFile(picked, source)
            }.onFailure { stopOn(it) }
        }
    }
    val pickKeyFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val key = readPickedFile(context, uri)
                keyFile?.fill(0)
                keyFile = key.data
                keyFileName = key.name
                keyHint = false
                issue = null
            }.onFailure { issue = classifyFailure(context, it) }
        }
    }

    fun openPreview(row: ImportRow) {
        val chosen = format ?: return
        val picked = file ?: return
        previewing = row
        previewDetails = null
        previewLoading = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.previewRowDetails(chosen, picked.data, password.ifEmpty { null }, keyFile, row.key) }
                .onSuccess { previewDetails = it }
                .onFailure {
                    onMessage(describe(context, it))
                    previewing = null
                }
            previewLoading = false
        }
    }

    fun back() {
        issue = null
        keyHint = false
        when (step) {
            ImportStep.Source -> onBack()
            ImportStep.Pick -> if (initialSource == null) step = ImportStep.Source else onBack()
            ImportStep.Credentials -> step = ImportStep.Pick
            ImportStep.Preview -> step = if (format?.let { app.vault.needsPassword(it) } == true) ImportStep.Credentials else ImportStep.Pick
            ImportStep.Placement -> step = ImportStep.Preview
            ImportStep.Summary -> onBack()
        }
    }

    BackHandler { back() }

    fun continueCredentials() {
        val chosen = format ?: return
        val picked = file ?: return
        if (chosen == ImportFormat.TESSERA_BACKUP && password.isEmpty()) {
            issue = ImportIssue(null, resources.getString(R.string.import_password_needed))
            return
        }
        busy = true
        issue = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val data = app.vault.previewImport(chosen, picked.data, password.ifEmpty { null }, keyFile)
                applyPreview(data)
            }.onFailure { failure ->
                val detail = (failure as? TesseraException.Invalid)?.detail.orEmpty()
                val damaged = failure is TesseraException.Corrupt || detail.contains("not a readable", ignoreCase = true) || detail.contains("damaged", ignoreCase = true)
                if (chosen == ImportFormat.KDBX && !damaged && keyFile == null && (failure is TesseraException.WrongPassword || failure is TesseraException.Invalid)) {
                    keyHint = true
                    issue = ImportIssue(null, resources.getString(R.string.import_wrong_password_or_key))
                } else {
                    issue = classifyFailure(context, failure)
                }
            }
            busy = false
        }
    }

    fun defaultPlacement() {
        placeGroup = false
        placeFolders = true
        placeNone = false
    }

    fun preparePlacement() {
        val chosenSource = source.orEmpty()
        val grouped = chosenSource == "apple" || BrowserDetection.isBrowserId(chosenSource)
        if (grouped) {
            placeGroup = true
            placeFolders = false
            placeNone = false
            placementGroup = sourceGroupName(chosenSource)
        } else {
            defaultPlacement()
        }
        step = ImportStep.Placement
    }

    fun runImport() {
        val chosen = format ?: return
        val picked = file ?: return
        val rows = preview?.rows ?: emptyList()
        val keys = rows.filter { it.status == ImportRowStatus.CONFLICT || selectedKeys.contains(it.key) }.map { it.key }
        val choices = ImportChoices(keys = keys, conflicts = conflictChoices, defaultConflict = defaultConflict)
        val groupName = placementGroup.trim().ifEmpty { sourceGroupName(source.orEmpty()) }
        val placement = if (placeGroup) Placement.GROUP else if (placeNone) Placement.GENERAL else Placement.KEEP_FOLDERS
        busy = true
        issue = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val report = app.vault.importFile(chosen, picked.data, password.ifEmpty { null }, keyFile, placement, groupName, choices)
                result = report
                password = ""
                keyFile?.fill(0)
                keyFile = null
                preview = null
                step = ImportStep.Summary
                if (!app.vault.needsPassword(chosen)) deleteCandidate = picked
            }.onFailure { issue = classifyFailure(context, it) }
            busy = false
        }
    }

    if (previewing != null) {
        BackHandler { previewing = null }
        ImportRowPreview(
            row = previewing!!,
            details = previewDetails,
            loading = previewLoading,
            onBack = { previewing = null },
            onMessage = onMessage,
            check = { password -> app.vault.checkPassword(password) },
        )
        return
    }

    Column(
        Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .testTag("importFlow"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.padding(horizontal = 20.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.import_back), { back() }, tag = "importBack")
            Text(stringResource(R.string.import_title), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        if (step == ImportStep.Preview) {
            val data = preview
            if (data != null) {
                ReviewList(
                    preview = data,
                    query = query,
                    onQuery = { query = it },
                    selectedKeys = selectedKeys,
                    onSelected = { selectedKeys = it },
                    conflictChoices = conflictChoices,
                    onConflicts = { conflictChoices = it },
                    defaultConflict = defaultConflict,
                    onDefault = { defaultConflict = it },
                    onOpen = { openPreview(it) },
                    onNext = {
                        if (skipPlacement) {
                            defaultPlacement()
                            runImport()
                        } else {
                            preparePlacement()
                        }
                    },
                    modifier = Modifier.weight(1f),
                )
            } else {
                Spacer(Modifier.weight(1f))
            }
        } else {
            Column(
                Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                when (step) {
                    ImportStep.Source -> {
                        Text(stringResource(R.string.import_source_title), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                        ImportSourcePanel(sources = sources) { info ->
                            source = info.id
                            step = ImportStep.Pick
                        }
                    }
                    ImportStep.Pick -> {
                        val chosenSource = source
                        Text(
                            if (chosenSource == null) stringResource(R.string.import_pick_tessera) else stringResource(sourcePickKey(chosenSource)),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.muted,
                        )
                        sources.firstOrNull { it.id == chosenSource }?.let { info ->
                            Text(
                                stringResource(sourceHelpKey(info.helpKey)),
                                style = MaterialTheme.typography.bodyMedium,
                                color = Palette.muted,
                                modifier = Modifier.testTag("importSourceHint"),
                            )
                        }
                        val chosen = file
                        val current = issue
                        if (current != null) {
                            IssueBlock(current)
                            PrimaryButton(
                                text = stringResource(R.string.import_error_choose_another),
                                onClick = {
                                    issue = null
                                    app.expectingReturn = true
                                    pickFile.launch(arrayOf("*/*"))
                                },
                                busy = busy,
                                tag = "importChooseFile",
                                fill = false,
                            )
                        } else {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Image(painterResource(sourceIcon(source.orEmpty())), contentDescription = null, modifier = Modifier.size(24.dp))
                                Text(
                                    if (source == null) stringResource(R.string.import_pick_tessera) else stringResource(sourcePickKey(source.orEmpty())),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = Palette.muted,
                                )
                            }
                            if (chosen != null && format != null) {
                                SourceFileHeader(source, chosen.name, "pickedFile")
                            }
                            if (chosen == null) {
                                PrimaryButton(
                                    text = stringResource(R.string.import_choose_button),
                                    onClick = {
                                        app.expectingReturn = true
                                        pickFile.launch(arrayOf("*/*"))
                                    },
                                    busy = busy,
                                    tag = "importChooseFile",
                                    fill = false,
                                )
                            } else {
                                OutlinedButton(
                                    text = stringResource(R.string.import_choose_another),
                                    onClick = {
                                        app.expectingReturn = true
                                        pickFile.launch(arrayOf("*/*"))
                                    },
                                    tag = "importChooseFile",
                                    fill = false,
                                )
                            }
                            if (chosen != null && format != null && !app.vault.needsPassword(format!!)) {
                                PrimaryButton(stringResource(R.string.import_continue), onClick = { continueCredentials() }, modifier = Modifier.testTag("importUnencryptedContinue"), tag = "", fill = false)
                            }
                        }
                    }
                    ImportStep.Credentials -> {
                        val chosen = format
                        val picked = file
                        SourceFileHeader(source, picked?.name.orEmpty(), "importFileName")
                        TesseraTextField(password, { password = it }, stringResource(R.string.import_password_label), secret = true, tag = "importPassword")
                        issue?.let { IssueBlock(it) }
                        if (chosen == ImportFormat.KDBX) {
                            val keyName = keyFileName
                            if (keyFile != null && keyName != null) {
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                    Text(
                                        stringResource(R.string.import_key_file_chosen, keyName),
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = Palette.muted,
                                        modifier = Modifier.weight(1f).testTag("keyFileChosen"),
                                    )
                                    QuietButton(stringResource(R.string.entry_remove), onClick = {
                                        keyFile?.fill(0)
                                        keyFile = null
                                        keyFileName = null
                                        keyHint = false
                                        issue = null
                                    }, flush = true, color = Palette.muted, tag = "removeKeyFile")
                                }
                            } else if (keyHint) {
                                QuietButton(stringResource(R.string.import_key_file), onClick = {
                                    app.expectingReturn = true
                                    pickKeyFile.launch(arrayOf("*/*"))
                                }, flush = true, tag = "importChooseKeyFile")
                            }
                        }
                        PrimaryButton(stringResource(if (busy) R.string.import_loading else R.string.import_continue), onClick = { continueCredentials() }, busy = busy, tag = "importContinue", fill = false)
                    }
                    ImportStep.Placement -> {
                        Text(stringResource(R.string.import_placement_title), style = MaterialTheme.typography.titleMedium, color = Palette.text)
                        Panel {
                            Column {
                                PlacementRow(stringResource(R.string.import_place_folders), placeFolders, "placeFolders") { placeFolders = true; placeGroup = false; placeNone = false }
                                Divider()
                                PlacementRow(stringResource(R.string.import_place_group), placeGroup, "placeGroup") { placeGroup = true; placeFolders = false; placeNone = false }
                                if (placeGroup) {
                                    TesseraTextField(placementGroup, { placementGroup = it }, stringResource(R.string.import_place_group_name), tag = "importGroupName")
                                }
                                Divider()
                                PlacementRow(stringResource(R.string.import_place_none), placeNone, "placeNoGroup") { placeNone = true; placeGroup = false; placeFolders = false }
                            }
                        }
                        PrimaryButton(stringResource(if (busy) R.string.import_importing else R.string.import_confirm), onClick = { runImport() }, busy = busy, tag = "importConfirm", fill = false)
                    }
                    ImportStep.Summary -> {
                        val report = result
                        if (report != null) {
                            Text(importResultLine(context, report), style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag("importSummary"))
                            importGroupsLine(context, report)?.let { groups ->
                                Text(groups, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("importGroups"))
                            }
                            importHealthCounts(context, report)?.let { counts ->
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    Text(counts, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("importHealthCounts"))
                                    QuietButton(stringResource(R.string.import_review), onClick = onHealth, flush = true, tag = "openHealth")
                                }
                            }
                            report.skipped.forEach { skipped ->
                                Text(
                                    context.getString(R.string.import_skipped_item, skipped.title, skipReason(context, skipped.reason)),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = Palette.muted,
                                    modifier = Modifier.testTag("importResultSkipped:" + skipped.title),
                                )
                            }
                            PrimaryButton(stringResource(R.string.import_done), onClick = { onDone(null) }, tag = "importDone", fill = false)
                        }
                    }
                    ImportStep.Preview -> {}
                }
                if (step != ImportStep.Preview && step != ImportStep.Pick && step != ImportStep.Credentials && step != ImportStep.Summary) {
                    issue?.let { IssueBlock(it) }
                }
            }
        }
        if (step == ImportStep.Preview) issue?.let {
            IssueBlock(it, modifier = Modifier.padding(horizontal = 20.dp))
        }
    }

    deleteCandidate?.let { picked ->
        Ungated {
            AlertDialog(
                onDismissRequest = { deleteCandidate = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.import_delete_title)) },
                text = { Text(stringResource(R.string.import_delete_text, picked.name), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        runCatching { DocumentsContract.deleteDocument(context.contentResolver, picked.uri) }
                        scope.launch(Dispatchers.Main.immediate) { onMessage(resources.getString(R.string.import_deleted, picked.name)) }
                        deleteCandidate = null
                    }, modifier = Modifier.testTag("importDeleteYes")) { Text(stringResource(R.string.import_delete_yes), color = Palette.danger) }
                },
                dismissButton = {
                    TextButton(onClick = { deleteCandidate = null }, modifier = Modifier.testTag("importDeleteNo")) { Text(stringResource(R.string.import_delete_no)) }
                },
            )
        }
    }
}

@Composable
private fun SourceFileHeader(source: String?, name: String, tag: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Image(painterResource(sourceIcon(source.orEmpty())), contentDescription = null, modifier = Modifier.size(28.dp))
        Text(name, style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag(tag))
    }
}

@Composable
private fun IssueBlock(issue: ImportIssue, modifier: Modifier = Modifier) {
    var expanded by remember(issue) { mutableStateOf(false) }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        issue.title?.let {
            Text(it, style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag("importErrorTitle"))
        }
        Text(issue.line, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("importError"))
        if (issue.steps.isNotEmpty()) {
            QuietButton(stringResource(R.string.import_how), onClick = { expanded = !expanded }, flush = true, color = Palette.accent, tag = "importHow")
            if (expanded) {
                issue.steps.forEachIndexed { index, step ->
                    Text("${index + 1}. $step", style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.testTag("importHowStep${index + 1}"))
                }
            }
        }
    }
}

private data class ReviewSection(val id: String, val title: Int, val rows: List<ImportRow>)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReviewList(
    preview: ImportPreview,
    query: String,
    onQuery: (String) -> Unit,
    selectedKeys: Set<String>,
    onSelected: (Set<String>) -> Unit,
    conflictChoices: Map<String, ConflictChoice>,
    onConflicts: (Map<String, ConflictChoice>) -> Unit,
    defaultConflict: ConflictChoice,
    onDefault: (ConflictChoice) -> Unit,
    onOpen: (ImportRow) -> Unit,
    onNext: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    var expanded by remember { mutableStateOf<Map<String, Boolean>>(emptyMap()) }
    var touched by remember(preview) { mutableStateOf(false) }
    val filtered = remember(preview.rows, query) {
        val text = query.trim()
        if (text.isEmpty()) preview.rows
        else preview.rows.filter { row -> row.title.contains(text, ignoreCase = true) || row.username.contains(text, ignoreCase = true) || row.host.contains(text, ignoreCase = true) }
    }
    val sections = remember(filtered) {
        listOf(
            ReviewSection("conflicts", R.string.import_section_conflicts, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.CONFLICT }),
            ReviewSection("updates", R.string.import_section_updates, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.UPDATE }),
            ReviewSection("copies", R.string.import_section_copies, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.COPY }),
            ReviewSection("recycle", R.string.import_section_recycle, filtered.filter { it.inRecycleBin }),
            ReviewSection("new", R.string.import_section_new, filtered.filter { !it.inRecycleBin && it.status == ImportRowStatus.NEW }),
        ).filter { it.rows.isNotEmpty() }
    }
    val conflictRows = preview.rows.filter { !it.inRecycleBin && it.status == ImportRowStatus.CONFLICT }
    fun choiceFor(row: ImportRow): ConflictChoice = conflictChoices[row.key] ?: defaultConflict
    val importable = preview.rows.count { row ->
        val conflict = row.status == ImportRowStatus.CONFLICT && !row.inRecycleBin
        if (conflict) return@count choiceFor(row) != ConflictChoice.SKIP
        selectedKeys.contains(row.key)
    }
    val header = previewSummary(context, preview).joinToString(" · ").ifEmpty { context.getString(R.string.import_nothing) }
    Column(modifier) {
        Text(
            header,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            modifier = Modifier.padding(horizontal = 20.dp).testTag("importReviewSummary"),
        )
        preview.skipped.forEach { skipped ->
            Text(
                context.getString(R.string.import_skipped_item, skipped.title, skipReason(context, skipped.reason)),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp).testTag("importPreviewSkipped:" + skipped.title),
            )
        }
        if (preview.rows.isNotEmpty()) {
            SearchField(query, onFocus = {}, onChange = onQuery)
        }
        val cover = Palette.background
        LazyColumn(
            Modifier
                .weight(1f)
                .drawWithContent {
                    drawContent()
                    // Hide clipped glyph tips from the row scrolling under the search field.
                    drawRect(cover, Offset.Zero, Size(size.width, 4.dp.toPx()))
                }
                .testTag("importReviewList"),
            contentPadding = PaddingValues(bottom = 24.dp),
        ) {
            sections.forEach { section ->
                val open = query.isNotBlank() || expanded[section.id] ?: (section.id != "copies" && section.id != "recycle")
                val keys = section.rows.map { it.key }
                val allSelected = keys.isNotEmpty() && keys.all { selectedKeys.contains(it) }
                item(key = "header:${section.id}") {
                    Column(Modifier.fillMaxWidth().padding(top = 4.dp)) {
                        Row(
                            Modifier.fillMaxWidth().padding(horizontal = 20.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Row(
                                Modifier.weight(1f).heightIn(min = 48.dp).clickable(role = Role.Button) {
                                    expanded = expanded + (section.id to !open)
                                }.testTag("sectionToggle:${section.id}"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    (stringResource(section.title) + " · ${section.rows.size}").uppercase(),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = Palette.faint,
                                )
                                Spacer(Modifier.width(4.dp))
                                Icon(
                                    Icons.Rounded.ExpandMore,
                                    contentDescription = null,
                                    tint = Palette.muted,
                                    modifier = Modifier.size(24.dp).rotate(if (open) 0f else -90f),
                                )
                            }
                            if (section.id != "conflicts") {
                                Box(
                                    Modifier.heightIn(min = 48.dp).clickable(role = Role.Button) {
                                        val next = selectedKeys.toMutableSet()
                                        if (allSelected) next.removeAll(keys.toSet())
                                        else next.addAll(keys)
                                        onSelected(next)
                                        touched = true
                                    }.padding(horizontal = 8.dp).testTag("sectionSelect:${section.id}"),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        stringResource(if (allSelected) R.string.import_select_none else R.string.import_select_all),
                                        style = MaterialTheme.typography.labelLarge,
                                        color = Palette.accent,
                                    )
                                }
                            }
                        }
                        if (section.id == "conflicts" && open && conflictRows.size > 1) {
                            FlowRow(
                                Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(stringResource(R.string.import_apply_all), style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.align(Alignment.CenterVertically))
                                Pill(stringResource(R.string.import_choice_keep_both), defaultConflict == ConflictChoice.KEEP_BOTH, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.KEEP_BOTH)
                                    touched = true
                                }, tag = "applyAll:keepBoth")
                                Pill(stringResource(R.string.import_choice_replace), defaultConflict == ConflictChoice.REPLACE, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.REPLACE)
                                    touched = true
                                }, tag = "applyAll:replace")
                                Pill(stringResource(R.string.import_choice_skip), defaultConflict == ConflictChoice.SKIP, {
                                    onConflicts(emptyMap())
                                    onDefault(ConflictChoice.SKIP)
                                    touched = true
                                }, tag = "applyAll:skip")
                            }
                        }
                    }
                }
                if (open) {
                    items(section.rows, key = { "row:${it.key}" }) { row ->
                        val conflict = row.status == ImportRowStatus.CONFLICT && !row.inRecycleBin
                        ReviewRow(
                            row = row,
                            checked = selectedKeys.contains(row.key),
                            onToggle = {
                                val next = selectedKeys.toMutableSet()
                                if (!next.add(row.key)) next.remove(row.key)
                                onSelected(next)
                                touched = true
                            },
                            onOpen = { onOpen(row) },
                            conflictChoice = if (conflict) choiceFor(row) else null,
                            onChoice = { choice ->
                                onConflicts(conflictChoices + (row.key to choice))
                                touched = true
                            },
                        )
                    }
                }
            }
            if (sections.isEmpty()) {
                item(key = "empty") {
                    Text(
                        if (query.isNotBlank()) stringResource(R.string.vault_no_matches, query.trim()) else stringResource(R.string.import_nothing),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 16.dp).testTag("importEmpty"),
                    )
                }
            }
        }
        Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
            DisabledReason(stringResource(R.string.reason_import_select), modifier = Modifier.padding(bottom = 8.dp), tag = "importReason", show = importable == 0 && touched)
            PrimaryButton(
                text = pluralStringResource(R.plurals.import_button, importable, importable),
                onClick = onNext,
                enabled = importable > 0,
                tag = "importNext",
                fill = false,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReviewRow(
    row: ImportRow,
    checked: Boolean,
    onToggle: () -> Unit,
    onOpen: () -> Unit,
    conflictChoice: ConflictChoice?,
    onChoice: (ConflictChoice) -> Unit,
) {
    val context = LocalContext.current
    val warnings = warningList(context, row)
    val detail = listOfNotNull(row.username.takeIf { it.isNotEmpty() }, row.host.takeIf { it.isNotEmpty() }).distinct().joinToString(" · ").ifEmpty { null }
    val tint by animateColorAsState(if (conflictChoice == null && checked) Palette.accent.copy(alpha = 0.12f) else Color.Transparent, label = "importRowSelection")
    Column(Modifier.fillMaxWidth().background(tint)) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClick = onOpen)
                .padding(start = 20.dp, end = if (conflictChoice == null) 8.dp else 20.dp, top = 10.dp, bottom = 10.dp)
                .testTag("importRow:${row.key}"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Avatar(row.title, websites = listOfNotNull(row.host.takeIf { it.isNotEmpty() }))
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                EntryLines(row.title.ifBlank { stringResource(R.string.vault_untitled) }, emptyList(), detail)
                if (warnings.isNotEmpty()) {
                    Text(
                        warnings.joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            row.group?.takeIf { it.isNotBlank() }?.let { group ->
                Spacer(Modifier.width(8.dp))
                Badge(group, Modifier.widthIn(max = 140.dp))
            }
            if (conflictChoice == null) {
                Box(
                    Modifier.size(48.dp).toggleable(value = checked, role = Role.Checkbox, onValueChange = { onToggle() }).testTag("importCheck:${row.key}"),
                    contentAlignment = Alignment.Center,
                ) {
                    SelectionMark(checked)
                }
            }
        }
        if (conflictChoice != null) {
            val existing = row.existingTitle.orEmpty()
            val group = row.existingGroup.orEmpty().takeIf { it.isNotBlank() }?.let { " " + stringResource(R.string.import_conflict_group, it) }.orEmpty()
            Text(
                stringResource(R.string.import_conflict_with, existing, group),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                modifier = Modifier.padding(start = 56.dp, end = 20.dp),
            )
            if (row.changedFields.isNotEmpty()) {
                Text(
                    stringResource(R.string.import_changed_fields, row.changedFields.joinToString(", ") { importFieldName(context, it) }),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.padding(start = 56.dp, end = 20.dp),
                )
            }
            FlowRow(
                Modifier.padding(start = 56.dp, end = 20.dp, top = 4.dp, bottom = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Pill(stringResource(R.string.import_choice_keep_both), conflictChoice == ConflictChoice.KEEP_BOTH, { onChoice(ConflictChoice.KEEP_BOTH) }, tag = "conflictChoice:${row.key}:keepBoth")
                Pill(stringResource(R.string.import_choice_replace), conflictChoice == ConflictChoice.REPLACE, { onChoice(ConflictChoice.REPLACE) }, tag = "conflictChoice:${row.key}:replace")
                Pill(stringResource(R.string.import_choice_skip), conflictChoice == ConflictChoice.SKIP, { onChoice(ConflictChoice.SKIP) }, tag = "conflictChoice:${row.key}:skip")
            }
        }
    }
}

private fun previewStatusText(context: Context, details: ImportRowDetails): String = when (details.status) {
    ImportRowStatus.NEW -> context.getString(R.string.import_preview_new)
    ImportRowStatus.COPY -> context.getString(R.string.import_preview_copy)
    ImportRowStatus.CONFLICT -> context.getString(R.string.import_preview_conflict, details.existing?.title.orEmpty())
    ImportRowStatus.UPDATE -> context.getString(R.string.import_preview_update, details.existing?.title.orEmpty())
}

private fun importShown(field: ImportField, revealed: Boolean): String =
    if (field.protected && !revealed) maskedValue(field.name, field.value) else shownValue(field.name, field.value)

@Composable
private fun PreviewField(field: ImportField, revealed: Boolean) {
    val context = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(importFieldName(context, field.name), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        Text(
            importShown(field, revealed),
            style = MaterialTheme.typography.bodyLarge,
            color = Palette.text,
            fontFamily = if (field.protected || field.name.startsWith("ssh.")) Mono else null,
            modifier = Modifier.testTag("previewField:${field.name}"),
        )
    }
}

@Composable
private fun SideBySideFields(details: ImportRowDetails, existing: ImportExisting, revealed: Boolean) {
    val context = LocalContext.current
    val left = existing.fields.associateBy { it.name }
    val right = details.fields.associateBy { it.name }
    val names = details.fields.map { it.name } + existing.fields.map { it.name }.filter { it !in right }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.testTag("previewCompare")) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
            Spacer(Modifier.width(112.dp))
            Text(stringResource(R.string.import_preview_in_tessera), style = MaterialTheme.typography.labelSmall, color = Palette.faint, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.import_preview_in_file), style = MaterialTheme.typography.labelSmall, color = Palette.faint, modifier = Modifier.weight(1f))
        }
        names.forEach { name ->
            val mine = left[name]
            val theirs = right[name]
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
                Text(importFieldName(context, name), style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.width(112.dp))
                Text(
                    mine?.let { importShown(it, revealed) } ?: "—",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (mine == null) Palette.faint else Palette.text,
                    modifier = Modifier.weight(1f).testTag("previewExisting:$name"),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    theirs?.let { importShown(it, revealed) } ?: "—",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (theirs == null) Palette.faint else Palette.text,
                    modifier = Modifier.weight(1f).testTag("previewFile:$name"),
                )
            }
        }
    }
}

@Composable
private fun ImportRowPreview(
    row: ImportRow,
    details: ImportRowDetails?,
    loading: Boolean,
    onBack: () -> Unit,
    onMessage: (String) -> Unit,
    check: suspend (String) -> Unit,
) {
    val context = LocalContext.current
    var revealed by remember(row.key) { mutableStateOf(false) }
    var askCheck by remember { mutableStateOf(false) }
    val hasSecrets = details?.let { data ->
        data.fields.any { it.protected } ||
            data.existing?.fields?.any { it.protected } == true ||
            data.history.any { version -> version.fields.any { it.protected } }
    } == true
    Column(Modifier.fillMaxSize().safeDrawingPadding().testTag("importPreview")) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.import_back), onBack, tag = "previewBack")
            Column(Modifier.weight(1f).padding(start = 4.dp)) {
                Text(
                    row.title.ifBlank { stringResource(R.string.vault_untitled) },
                    style = MaterialTheme.typography.titleLarge,
                    color = Palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.testTag("previewTitle"),
                )
                details?.let {
                    Text(
                        previewStatusText(context, it),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.testTag("previewStatus"),
                    )
                }
            }
            if (hasSecrets) {
                QuietButton(
                    stringResource(if (revealed) R.string.field_hide else R.string.field_show),
                    onClick = { if (revealed) revealed = false else askCheck = true },
                    color = Palette.accent,
                    tag = "previewShow",
                )
            }
        }
        if (details == null) {
            Text(
                stringResource(if (loading) R.string.import_loading else R.string.import_nothing),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp).testTag("previewLoading"),
            )
        } else {
            Column(
                Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                val existing = details.existing
                if (existing != null) {
                    SideBySideFields(details, existing, revealed)
                } else {
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        details.fields.forEach { field -> PreviewField(field, revealed) }
                    }
                }
                if (details.history.isNotEmpty()) {
                    val now = rememberNow()
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            stringResource(R.string.item_history, details.history.size),
                            style = MaterialTheme.typography.titleMedium,
                            color = Palette.text,
                            modifier = Modifier.testTag("previewHistory"),
                        )
                        details.history.forEachIndexed { index, version ->
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.testTag("previewVersion:$index")) {
                                Text(ago(context, version.at.toLong(), now), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                                version.fields.forEach { field -> PreviewField(field, revealed) }
                            }
                        }
                    }
                }
                if (details.fields.isEmpty() && details.history.isEmpty()) {
                    Text(stringResource(R.string.import_nothing), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                }
            }
        }
    }
    if (askCheck) {
        PasswordDialog(
            title = stringResource(R.string.import_preview_check_title),
            text = stringResource(R.string.import_preview_quick_text),
            action = stringResource(R.string.field_show),
            busyAction = stringResource(R.string.import_preview_checking),
            tag = "previewCheck",
            run = { password ->
                check(password)
                true
            },
            onDone = { ok ->
                askCheck = false
                if (ok == true) revealed = true
            },
            label = stringResource(R.string.backup_master_password),
        )
    }
}

private fun importFieldName(context: Context, name: String): String = when {
    name == TITLE -> context.getString(R.string.field_title)
    name.startsWith(PASSKEY) -> context.getString(R.string.item_passkey)
    name.startsWith(CUSTOM) -> if (name.removePrefix(CUSTOM).equals("TOTP", ignoreCase = true)) context.getString(R.string.item_one_time_code) else name.removePrefix(CUSTOM)
    else -> label(context, name, Kind.LOGIN)
}

private fun warningList(context: Context, row: ImportRow): List<String> {
    val kinds = row.warnings.map { it.kind }.distinct().toMutableList()
    if (row.expired && !kinds.contains("expired")) kinds.add(0, "expired")
    return kinds.map { warningText(context, it) }
}

@Composable
private fun PlacementRow(label: String, selected: Boolean, tag: String, onPick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .selectable(selected = selected, role = Role.RadioButton, onClick = onPick)
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
        Spacer(Modifier.width(10.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = Palette.text)
    }
}

@Composable
fun OnboardingImportScreen(activity: androidx.fragment.app.FragmentActivity) {
    val app = TesseraApplication.of(activity)
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)

    fun finish(groupId: String? = null) {
        scope.launch(Dispatchers.Main.immediate) {
            if (groupId != null) app.filters.group.value = groupId
            keepFingerprint(activity, settings)
            app.vault.enter()
        }
    }

    ImportFlowScreen(
        skipPlacement = true,
        onBack = { finish() },
        onDone = { groupId -> finish(groupId) },
        onHealth = {
            app.pendingRoute = "health"
            finish()
        },
    )
}

@Composable
fun BringPasswordsScreen(activity: androidx.fragment.app.FragmentActivity, onFinish: () -> Unit) {
    var source by remember { mutableStateOf<String?>(null) }
    val app = TesseraApplication.of(activity)
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    val sources = remember { app.vault.importSources(BrowserDetection.installedIds(context)) }

    fun finish(groupId: String? = null) {
        scope.launch(Dispatchers.Main.immediate) {
            if (groupId != null) app.filters.group.value = groupId
            keepFingerprint(activity, settings)
            app.vault.enter()
            onFinish()
        }
    }

    val chosen = source
    if (chosen == null) {
        Column(
            Modifier
                .fillMaxSize()
                .safeDrawingPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 32.dp)
                .testTag("bring"),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Brand(stringResource(R.string.bring_title))
            Text(stringResource(R.string.bring_text), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            ImportSourcePanel(sources = sources, tagPrefix = "bring") { info -> source = info.id }
            QuietButton(stringResource(R.string.import_source_skip), onClick = { finish() }, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "bringSkip")
        }
    } else {
        ImportFlowScreen(
            initialSource = chosen,
            onBack = { source = null },
            onDone = { groupId -> finish(groupId) },
            onHealth = {
                app.pendingRoute = "health"
                finish()
            },
            onMessage = {},
        )
    }
}

@Composable
fun ExportDialog(
    onDismiss: () -> Unit,
    onSave: (ExportedFile) -> Unit,
) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val throttle = rememberThrottle()

    fun unlock() {
        if (busy || password.isEmpty() || throttle.active) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.exportFile(password) }
                .onSuccess { exported ->
                    password = ""
                    onSave(exported)
                }
                .onFailure { if (!throttle.adopt(it)) error = describe(context, it) }
            busy = false
        }
    }

    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDismiss() },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.backup_export_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(stringResource(R.string.backup_export_text), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                    TesseraTextField(password, { password = it; passwordTouched = true }, stringResource(R.string.backup_master_password), secret = true, imeAction = if (throttle.active) ImeAction.None else ImeAction.Done, onDone = { unlock() }, tag = "exportPassword")
                    val shown = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else error
                    shown?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("exportError")) }
                    DisabledReason(stringResource(R.string.reason_master_password), tag = "exportReason", show = password.isEmpty() && passwordTouched)
                }
            },
            confirmButton = {
                TextButton(onClick = { unlock() }, enabled = !busy && password.isNotEmpty() && !throttle.active, modifier = Modifier.testTag("exportConfirm")) {
                    Text(if (busy) stringResource(R.string.backup_encrypting) else stringResource(R.string.backup_export))
                }
            },
            dismissButton = { TextButton(onClick = onDismiss, enabled = !busy) { Text(stringResource(R.string.backup_cancel)) } },
        )
    }
}
