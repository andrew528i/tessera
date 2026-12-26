package dev.panzer.tessera.ui.screens

import android.Manifest
import android.content.Intent
import android.text.format.DateUtils
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberSliderState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.LOCK_CHOICES
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.key
import dev.panzer.tessera.data.minutes
import uniffi.tessera.HiddenInfo
import uniffi.tessera.LockAfter
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.generator
import dev.panzer.tessera.data.passwordLength
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.EntryChoice
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PanelSlice
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.offlineLine
import dev.panzer.tessera.ui.components.waitingLine
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.ThemeMode
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.PasswordHealth
import uniffi.tessera.Style
import uniffi.tessera.generatorLengths

@Composable
internal fun Header(title: String, onBack: () -> Unit, titleModifier: Modifier = Modifier, action: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.settings_back), onBack, tag = "back")
        Text(title, style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.weight(1f).then(titleModifier))
        action()
    }
}

@Composable
private fun ToggleRow(title: String, subtitle: String?, checked: Boolean, onChange: (Boolean) -> Unit, tag: String, onClick: (() -> Unit)? = null) {
    SettingRow(
        title = title,
        subtitle = subtitle,
        onClick = onClick,
        toggled = checked,
        onToggle = onChange,
        trailing = { Toggle(checked, if (onClick != null) onChange else null, tag) },
    )
}

@Composable
private fun Toggle(checked: Boolean, onChange: ((Boolean) -> Unit)?, tag: String) {
    Switch(
        checked = checked,
        onCheckedChange = onChange,
        modifier = Modifier.testTag(tag),
        colors = SwitchDefaults.colors(checkedTrackColor = Palette.accent, uncheckedTrackColor = Palette.raised, uncheckedBorderColor = Palette.outline),
    )
}

@Composable
fun SettingsScreen(
    activity: FragmentActivity,
    onBack: () -> Unit,
    onGroups: () -> Unit,
    onTrash: () -> Unit,
    onGenerated: () -> Unit,
    onGenerator: () -> Unit,
    onHealth: () -> Unit,
    onDevices: () -> Unit,
    onPermissions: () -> Unit,
    onJournal: () -> Unit,
    onImport: () -> Unit,
    onNextSteps: () -> Unit,
    onHiddenSpaces: () -> Unit,
    onMessage: (String) -> Unit,
    openChangePassword: Boolean = false,
    onChangePasswordConsumed: () -> Unit = {},
) {
    val app = TesseraApplication.of(activity)
    val vault = app.vault
    val biometric = app.biometric
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val sync by vault.sync.collectAsStateWithLifecycle()
    val groups by vault.groups.collectAsStateWithLifecycle()
    val generated by app.generated.items.collectAsStateWithLifecycle()
    val entries by vault.entries.collectAsStateWithLifecycle()
    var trashCount by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(entries) { trashCount = runCatching { vault.trashed().size }.getOrNull() }
    val scope = rememberCoroutineScope()
    var changing by remember { mutableStateOf(false) }
    LaunchedEffect(openChangePassword) {
        if (openChangePassword) {
            changing = true
            onChangePasswordConsumed()
        }
    }
    var pickingLock by remember { mutableStateOf(false) }
    var pickingTheme by remember { mutableStateOf(false) }
    var exporting by remember { mutableStateOf(false) }
    var resetting by remember { mutableStateOf(false) }
    val now = rememberNow()

    Column(
        Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(bottom = 32.dp),
    ) {
        Header(
            stringResource(R.string.settings_title),
            onBack,
            titleModifier = Modifier.combinedClickable(onClick = {}, onLongClick = onHiddenSpaces).testTag("settingsTitle"),
        )
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Column {
                SectionLabel(stringResource(R.string.settings_sync_section))
                Panel {
                    Column {
                        SettingRow(
                            title = stringResource(R.string.settings_sync_now),
                            subtitle = listOfNotNull(
                                when {
                                    sync.running -> stringResource(R.string.settings_syncing)
                                    sync.error != null -> sync.error
                                    else -> null
                                },
                                waitingLine(activity, sync) ?: offlineLine(activity, sync, now) ?: if (sync.last > 0) stringResource(R.string.settings_last_synced, ago(activity, sync.last, now)) else null,
                            ).joinToString(". ").ifEmpty { null },
                            onClick = {
                                if (sync.running) return@SettingRow
                                scope.launch(Dispatchers.Main.immediate) {
                                    runCatching { vault.syncNow(manual = true) }
                                        .onSuccess { onMessage(activity.resources.getQuantityString(R.plurals.settings_synced_with, it.peers.toInt(), it.peers.toInt(), it.received.toInt(), it.sent.toInt())) }
                                        .onFailure { onMessage(describe(activity, it)) }
                                }
                            },
                            tag = "syncNow",
                        )
                        Divider()
                        SettingRow(stringResource(R.string.settings_devices), null, onClick = onDevices, tag = "devices")
                        Divider()
                        ToggleRow(
                            title = stringResource(R.string.settings_background_sync),
                            subtitle = stringResource(R.string.settings_background_sync_wifi),
                            checked = settings.backgroundSync,
                            onChange = { scope.launch(Dispatchers.Main.immediate) { app.settings.setBackgroundSync(it) } },
                            tag = "backgroundSyncToggle",
                        )
                    }
                }
            }
            Column {
                SectionLabel(stringResource(R.string.settings_organize_section))
                Panel {
                    Column {
                        SettingRow(stringResource(R.string.settings_groups), pluralStringResource(R.plurals.settings_groups_count, groups.size, groups.size), onClick = onGroups, tag = "groups")
                        Divider()
                        SettingRow(
                            stringResource(R.string.settings_generated),
                            if (generated.isEmpty()) null else pluralStringResource(R.plurals.settings_generated_unsaved, generated.size, generated.size),
                            onClick = onGenerated,
                            tag = "generatedList",
                        )
                        Divider()
                        SettingRow(
                            stringResource(R.string.settings_trash),
                            when (val size = trashCount) {
                                null, 0 -> null
                                else -> pluralStringResource(R.plurals.settings_trash_count, size, size)
                            },
                            onClick = onTrash,
                            tag = "trashList",
                        )
                    }
                }
            }
            Column {
                SectionLabel(stringResource(R.string.settings_passwords_section))
                Panel {
                    Column {
                        SettingRow(stringResource(R.string.settings_health), stringResource(R.string.settings_health_subtitle), onClick = onHealth, tag = "health")
                        Divider()
                        val (style, length) = settings.generator()
                        SettingRow(stringResource(R.string.settings_generator), generatorSummary(style, length), onClick = onGenerator, tag = "generator")
                    }
                }
            }
            val grants = rememberGrants(activity)
            val sms = rememberPermissionRequest(activity, Manifest.permission.RECEIVE_SMS) {
                scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) }
            }
            val notifications = rememberPermissionRequest(activity, Manifest.permission.POST_NOTIFICATIONS) {
                scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) }
            }
            if (grants.smsCodes) {
                Column {
                    SectionLabel(stringResource(R.string.settings_sms_section))
                    Panel {
                        Column {
                            ToggleRow(
                                title = stringResource(R.string.settings_sms_codes),
                                subtitle = if (sms.blocked && !grants.sms) stringResource(R.string.setup_blocked_help) else null,
                                onClick = if (sms.blocked && !grants.sms) grants::appInfo else null,
                                checked = settings.smsCodes && grants.sms,
                                onChange = { enabled ->
                                    when {
                                        enabled && !grants.sms -> sms.launch()
                                        else -> scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(enabled) }
                                    }
                                },
                                tag = "smsToggle",
                            )
                            Divider()
                            ToggleRow(
                                title = stringResource(R.string.settings_sms_notification),
                                subtitle = if (notifications.blocked && !grants.notifications) stringResource(R.string.setup_blocked_help) else null,
                                onClick = if (notifications.blocked && !grants.notifications) grants::appInfo else null,
                                checked = settings.smsNotification && grants.notifications,
                                onChange = { enabled ->
                                    when {
                                        enabled && !grants.notifications -> notifications.launch()
                                        else -> scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(enabled) }
                                    }
                                },
                                tag = "smsNotificationToggle",
                            )
                            Divider()
                            ToggleRow(
                                title = stringResource(R.string.settings_sms_relay),
                                subtitle = null,
                                checked = settings.smsRelay,
                                onChange = { scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsRelay(it) } },
                                tag = "smsRelayToggle",
                            )
                        }
                    }
                }
            }
            Column {
                SectionLabel(stringResource(R.string.settings_security_section))
                Panel {
                    Column {
                        SettingRow(
                            title = stringResource(R.string.settings_lock_after),
                            subtitle = stringResource(R.string.settings_lock_subtitle),
                            onClick = { pickingLock = true },
                            trailing = { Text(lockChoice(settings.lockAfter), color = Palette.accent, style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(end = 12.dp)) },
                            tag = "autoLock",
                            subtitleFullWidth = true,
                        )
                        Divider()
                        SettingRow(
                            title = stringResource(R.string.settings_permissions_section),
                            subtitle = if (grants.notAllowed == 0) {
                                stringResource(R.string.permissions_all_allowed)
                            } else {
                                pluralStringResource(R.plurals.permissions_missing, grants.notAllowed, grants.notAllowed)
                            },
                            onClick = onPermissions,
                            tag = "permissions",
                        )
                        Divider()
                        if (rememberHiddenSteps(settings, entries.isEmpty())) {
                            SettingRow(
                                stringResource(R.string.steps_show),
                                null,
                                onClick = {
                                    scope.launch(Dispatchers.Main.immediate) {
                                        app.settings.showSteps()
                                        app.filters.group.value = ALL_GROUPS
                                        onNextSteps()
                                    }
                                },
                                tag = "showSteps",
                            )
                            Divider()
                        }
                        if (!biometric.available) {
                            SettingRow(
                                title = stringResource(R.string.settings_biometric),
                                subtitle = stringResource(R.string.settings_biometric_missing),
                                onClick = {
                                    app.expectingReturn = true
                                    activity.startActivity(Intent(android.provider.Settings.ACTION_BIOMETRIC_ENROLL))
                                },
                                tag = "enrollFingerprint",
                            )
                        } else ToggleRow(
                            title = stringResource(R.string.settings_biometric),
                            subtitle = null,
                            checked = settings.biometric && biometric.enrolled,
                            onChange = { enabled ->
                                scope.launch(Dispatchers.Main.immediate) {
                                    if (enabled) {
                                        runCatching { turnOnBiometric(activity) }.onFailure { onMessage(describe(activity, it)) }
                                    } else {
                                        biometric.disable()
                                        app.settings.setBiometric(false)
                                    }
                                }
                            },
                            tag = "biometricToggle",
                        )
                        Divider()
                        ToggleRow(
                            title = stringResource(R.string.settings_block_screenshots),
                            subtitle = null,
                            checked = settings.secureScreen,
                            onChange = { scope.launch(Dispatchers.Main.immediate) { app.settings.setSecureScreen(it) } },
                            tag = "secureToggle",
                        )
                        Divider()
                        if (vault.isHidden()) {
                            SettingRow(stringResource(R.string.settings_change_password), stringResource(R.string.settings_change_password_ordinary), onClick = null, tag = "changePassword", color = Palette.muted)
                        } else {
                            SettingRow(stringResource(R.string.settings_change_password), stringResource(R.string.settings_change_password_subtitle), onClick = { changing = true }, tag = "changePassword")
                        }
                        Divider()
                        SettingRow(stringResource(R.string.settings_lock_now), null, onClick = { vault.lock() }, tag = "lockNow")
                    }
                }
            }
            Column {
                SectionLabel(stringResource(R.string.settings_appearance_section))
                Panel {
                    Column {
                        SettingRow(
                            title = stringResource(R.string.settings_theme),
                            subtitle = null,
                            onClick = { pickingTheme = true },
                            trailing = { Text(themeChoice(settings.theme), color = Palette.accent, style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(end = 12.dp)) },
                            tag = "theme",
                        )
                        Divider()
                        ToggleRow(
                            title = stringResource(R.string.settings_website_icons),
                            subtitle = stringResource(R.string.settings_website_icons_subtitle),
                            checked = settings.websiteIcons,
                            onChange = { enabled ->
                                scope.launch(Dispatchers.Main.immediate) {
                                    app.settings.setWebsiteIcons(enabled)
                                    if (!enabled) WebsiteIcons.clear(activity)
                                }
                            },
                            tag = "iconsToggle",
                        )
                    }
                }
            }
            ImportExportSettings(onMessage, onImport = onImport, exportOpen = exporting, onExportOpenChange = { exporting = it })
            Column {
                SectionLabel(stringResource(R.string.settings_troubleshooting_section))
                Panel {
                    SettingRow(stringResource(R.string.journal_title), stringResource(R.string.journal_row_subtitle), onClick = onJournal, tag = "journal")
                }
            }
            Column {
                SectionLabel(stringResource(R.string.backup_phone_section))
                Panel {
                    SettingRow(
                        stringResource(R.string.backup_reset),
                        stringResource(R.string.backup_reset_subtitle),
                        onClick = { resetting = true },
                        tag = "resetPhone",
                        color = Palette.danger,
                    )
                }
            }
        }
    }

    if (resetting) {
        ResetDialog(
            activity = activity,
            onExport = {
                resetting = false
                exporting = true
            },
            onDone = { resetting = false },
        )
    }

    if (pickingTheme) {
        Ungated {
            AlertDialog(
                onDismissRequest = { pickingTheme = false },
                modifier = Modifier.veiled().widthIn(max = 380.dp).fillMaxWidth(0.96f),
                properties = DialogProperties(usePlatformDefaultWidth = false),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.settings_theme)) },
                text = {
                    Column {
                        ThemeMode.CHOICES.forEach { choice ->
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(MaterialTheme.shapes.small)
                                    .selectable(selected = settings.theme == choice, role = Role.RadioButton) {
                                        pickingTheme = false
                                        scope.launch(Dispatchers.Main.immediate) { app.settings.setTheme(choice) }
                                    }
                                    .padding(vertical = 10.dp)
                                    .testTag("theme:${choice.key}"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = settings.theme == choice, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
                                Spacer(Modifier.width(12.dp))
                                Text(themeChoice(choice), color = Palette.text)
                            }
                        }
                    }
                },
                confirmButton = { TextButton(onClick = { pickingTheme = false }) { Text(stringResource(R.string.settings_close)) } },
            )
        }
    }

    if (pickingLock) {
        Ungated {
            AlertDialog(
                onDismissRequest = { pickingLock = false },
                modifier = Modifier.veiled().widthIn(max = 380.dp).fillMaxWidth(0.96f),
                properties = DialogProperties(usePlatformDefaultWidth = false),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.settings_lock_after)) },
                text = {
                    Column {
                        LOCK_CHOICES.forEach { choice ->
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(MaterialTheme.shapes.small)
                                    .selectable(selected = settings.lockAfter == choice, role = Role.RadioButton) {
                                        pickingLock = false
                                        scope.launch(Dispatchers.Main.immediate) { app.settings.setLockAfter(choice) }
                                    }
                                    .padding(vertical = 10.dp)
                                    .testTag("autoLock:${choice.key}"),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = settings.lockAfter == choice, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
                                Spacer(Modifier.width(12.dp))
                                Text(lockChoice(choice), color = Palette.text)
                            }
                        }
                    }
                },
                confirmButton = { TextButton(onClick = { pickingLock = false }) { Text(stringResource(R.string.settings_close)) } },
            )
        }
    }

    if (changing) ChangePassword(
        onDone = { message ->
            changing = false
            if (message != null) onMessage(message)
        },
    )
}

@Composable
private fun ChangePassword(onDone: (String?) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf("") }
    var new by remember { mutableStateOf("") }
    var repeat by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val throttle = rememberThrottle()
    val ready = !busy && !throttle.active && current.isNotEmpty() && new.passwordLength() >= 8 && new == repeat

    fun change() {
        if (!ready) return
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.changePassword(current, new) }
                .onSuccess {
                    app.biometric.disable()
                    app.settings.setBiometric(false)
                    onDone(resources.getString(R.string.settings_password_changed))
                }
                .onFailure { if (!throttle.adopt(it)) error = describe(context, it) }
            busy = false
        }
    }

    Ungated {
        AlertDialog(
            onDismissRequest = { if (!busy) onDone(null) },
            modifier = Modifier.veiled(),
            containerColor = Palette.surface,
            title = { Text(stringResource(R.string.settings_change_password)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    TesseraTextField(current, { current = it }, stringResource(R.string.settings_current_password), secret = true, tag = "currentPassword")
                    TesseraTextField(new, { new = it }, stringResource(R.string.settings_new_password), secret = true, tag = "newPassword")
                    if (new.isNotEmpty() && new.passwordLength() < 8) Text(stringResource(R.string.settings_password_short), color = Palette.warning, style = MaterialTheme.typography.bodySmall)
                    TesseraTextField(repeat, { repeat = it }, stringResource(R.string.settings_repeat_password), secret = true, imeAction = if (throttle.active) ImeAction.None else ImeAction.Done, onDone = { if (ready) change() }, tag = "repeatPassword")
                    if (repeat.isNotEmpty() && repeat != new) Text(stringResource(R.string.settings_passwords_differ), color = Palette.warning, style = MaterialTheme.typography.bodySmall)
                    Text(stringResource(R.string.settings_password_spreads), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                    val shown = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else error
                    shown?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("changeError")) }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = ready,
                    onClick = { change() },
                    modifier = Modifier.testTag("confirmChange"),
                ) {
                    Text(if (busy) stringResource(R.string.settings_changing) else stringResource(R.string.settings_change))
                }
            },
            dismissButton = { TextButton(onClick = { onDone(null) }, enabled = !busy) { Text(stringResource(R.string.settings_cancel)) } },
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun HiddenSpacesScreen(activity: FragmentActivity, onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val scope = rememberCoroutineScope()
    val hiddenInfo by vault.hiddenInfo.collectAsStateWithLifecycle()
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val inside = vault.isHidden()
    var newPassword by remember { mutableStateOf("") }
    var repeat by remember { mutableStateOf("") }
    var deletePassword by remember { mutableStateOf("") }
    var newTouched by remember { mutableStateOf(false) }
    var repeatTouched by remember { mutableStateOf(false) }
    var deleteTouched by remember { mutableStateOf(false) }
    var busyCreate by remember { mutableStateOf(false) }
    var busyDelete by remember { mutableStateOf(false) }
    var createError by remember { mutableStateOf<String?>(null) }
    var deleteError by remember { mutableStateOf<String?>(null) }
    var createNote by remember { mutableStateOf<String?>(null) }
    var deleteNote by remember { mutableStateOf<String?>(null) }
    var confirming by remember { mutableStateOf(false) }
    val throttle = rememberThrottle()
    val createReady = newPassword.passwordLength() >= 8 && repeat == newPassword
    val createInteracted = newTouched || repeatTouched
    val newReason = if (createInteracted) when {
        newPassword.isEmpty() -> stringResource(R.string.hidden_reason_empty)
        newPassword.passwordLength() < 8 -> stringResource(R.string.settings_password_short)
        else -> null
    } else null
    val repeatReason = if (createInteracted) when {
        repeat.isEmpty() -> stringResource(R.string.hidden_reason_repeat)
        repeat != newPassword -> stringResource(R.string.settings_passwords_differ)
        else -> null
    } else null
    val deleteReason = if (deleteTouched && deletePassword.isEmpty()) stringResource(R.string.hidden_reason_delete_empty) else null
    val deleteReady = deletePassword.isNotEmpty() && !busyCreate && !busyDelete && !throttle.active

    suspend fun confirmed(): Boolean =
        if (!app.biometric.available || !app.biometric.enrolled || !settings.biometric) true else app.biometric.confirm(activity, resources.getString(R.string.hidden_biometric_title))

    fun create() {
        if (!createReady || busyCreate || busyDelete) return
        busyCreate = true
        createError = null
        createNote = null
        scope.launch(Dispatchers.Main.immediate) {
            if (confirmed()) {
                runCatching { app.vault.createHiddenSpaceOpen(newPassword) }
                    .onSuccess {
                        newPassword = ""
                        repeat = ""
                        newTouched = false
                        repeatTouched = false
                        onMessage(resources.getString(R.string.hidden_created))
                    }
                    .onFailure { createError = describe(context, it) }
            } else {
                createNote = resources.getString(R.string.hidden_cancelled)
            }
            busyCreate = false
        }
    }

    fun remove() {
        if (!deleteReady) return
        deleteError = null
        deleteNote = null
        scope.launch(Dispatchers.Main.immediate) {
            if (confirmed()) {
                busyDelete = true
                runCatching { app.vault.deleteHiddenSpace(deletePassword) }
                    .onSuccess { closed ->
                        deletePassword = ""
                        deleteTouched = false
                        if (!closed) onMessage(resources.getString(R.string.hidden_deleted))
                    }
                    .onFailure { if (!throttle.adopt(it)) deleteError = describe(context, it) }
            } else {
                deleteNote = resources.getString(R.string.hidden_cancelled)
            }
            confirming = false
            busyDelete = false
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Header(stringResource(R.string.hidden_spaces_title), onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Text(
                stringResource(if (inside) R.string.hidden_spaces_inside_intro else R.string.hidden_spaces_intro),
                color = Palette.muted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.testTag("hiddenIntro"),
            )
            hiddenInfo?.let { info ->
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (info.waitingForDevices) Text(hiddenWaiting(info), color = Palette.warning, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("hiddenWaiting"))
                    if (info.weakerDeniability) Text(stringResource(R.string.hidden_warning_size), color = Palette.warning, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (!inside) {
                Column {
                    SectionLabel(stringResource(R.string.hidden_create_section))
                    Panel {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            TesseraTextField(
                                newPassword,
                                { newPassword = it; newTouched = true; createError = null; createNote = null },
                                stringResource(R.string.hidden_password),
                                secret = true,
                                imeAction = ImeAction.Next,
                                tag = "hiddenNewPassword",
                            )
                            newReason?.let {
                                Text(it, color = Palette.warning, style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag("hiddenCreateReason"))
                            }
                            TesseraTextField(
                                repeat,
                                { repeat = it; repeatTouched = true; createError = null; createNote = null },
                                stringResource(R.string.hidden_repeat),
                                secret = true,
                                imeAction = ImeAction.Done,
                                onDone = { newTouched = true; repeatTouched = true; create() },
                                tag = "hiddenRepeat",
                            )
                            repeatReason?.let {
                                Text(it, color = Palette.warning, style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag("hiddenRepeatReason"))
                            }
                            createError?.let {
                                Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("hiddenCreateError"))
                            }
                            createNote?.let {
                                Text(it, color = Palette.muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("hiddenCreateCancelled"))
                            }
                            PrimaryButton(
                                text = if (busyCreate) stringResource(R.string.hidden_creating) else stringResource(R.string.edit_create),
                                onClick = { create() },
                                enabled = createReady && !busyDelete,
                                busy = busyCreate,
                                tag = "hiddenCreate",
                            )
                        }
                    }
                }
            }
            Column {
                SectionLabel(stringResource(if (inside) R.string.hidden_delete_this_section else R.string.hidden_delete_section))
                Panel {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (!inside) {
                            Text(stringResource(R.string.hidden_delete_hint), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                        }
                        TesseraTextField(
                            deletePassword,
                            { deletePassword = it; deleteTouched = true; deleteError = null; deleteNote = null },
                            stringResource(R.string.hidden_delete_field),
                            secret = true,
                            imeAction = if (throttle.active) ImeAction.None else ImeAction.Done,
                            onDone = { deleteTouched = true; if (deleteReady) confirming = true },
                            tag = "hiddenDeletePassword",
                        )
                        deleteReason?.let {
                            Text(it, color = Palette.warning, style = MaterialTheme.typography.bodySmall, modifier = Modifier.testTag("hiddenDeleteReason"))
                        }
                        val shownDeleteError = if (throttle.active) context.getString(R.string.error_throttled, throttle.seconds) else deleteError
                        shownDeleteError?.let {
                            Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("hiddenDeleteError"))
                        }
                        deleteNote?.let {
                            Text(it, color = Palette.muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("hiddenDeleteCancelled"))
                        }
                        OutlinedButton(
                            text = stringResource(if (inside) R.string.hidden_delete_this_action else R.string.hidden_delete_action),
                            onClick = { if (deleteReady) confirming = true },
                            color = Palette.danger,
                            enabled = deleteReady,
                            busy = busyDelete,
                            tag = "hiddenDelete",
                        )
                    }
                }
            }
        }
    }

    if (confirming) {
        val large = LocalDensity.current.fontScale > 1.3f
        Ungated {
            Dialog(
                onDismissRequest = { if (!busyDelete) confirming = false },
                properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnClickOutside = !busyDelete, dismissOnBackPress = !busyDelete),
            ) {
                Column(
                    Modifier
                        .then(
                            if (large) Modifier.fillMaxSize()
                            else Modifier.widthIn(max = 420.dp).fillMaxWidth().padding(horizontal = 16.dp, vertical = 24.dp),
                        )
                        .veiled()
                        .clip(if (large) RectangleShape else MaterialTheme.shapes.extraLarge)
                        .background(Palette.surface)
                        .verticalScroll(rememberScrollState())
                        .padding(if (large) 16.dp else 24.dp),
                    verticalArrangement = Arrangement.spacedBy(if (large) 12.dp else 16.dp),
                ) {
                    Text(stringResource(R.string.hidden_delete_confirm_title), style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.testTag("hiddenDeleteTitle"))
                    Text(
                        stringResource(R.string.hidden_delete_confirm_text),
                        color = Palette.muted,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.testTag("hiddenDeleteBody"),
                    )
                    val cancel: @Composable () -> Unit = {
                        TextButton(onClick = { confirming = false }, enabled = !busyDelete) { Text(stringResource(R.string.settings_cancel)) }
                    }
                    val confirm: @Composable () -> Unit = {
                        TextButton(onClick = { remove() }, enabled = !busyDelete, modifier = Modifier.testTag("hiddenDeleteConfirm")) {
                            Text(if (busyDelete) stringResource(R.string.hidden_deleting) else stringResource(if (inside) R.string.hidden_delete_this_action else R.string.hidden_delete_action), color = Palette.danger)
                        }
                    }
                    if (large) {
                        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            cancel()
                            confirm()
                        }
                    } else {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                            cancel()
                            confirm()
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun GroupsScreen(onBack: () -> Unit, onMessage: (String) -> Unit, onUndoable: (String, suspend () -> Unit) -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val latestGroups by rememberUpdatedState(groups)
    var editing by remember { mutableStateOf<GroupInfo?>(null) }
    var creating by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<GroupInfo?>(null) }
    var dragging by remember { mutableStateOf<Int?>(null) }
    var offset by remember { mutableFloatStateOf(0f) }
    val heights = remember { mutableStateMapOf<Int, Float>() }
    fun top(index: Int): Float {
        var y = 0f
        for (i in 0 until index) y += heights[i] ?: 0f
        return y
    }
    fun landing(from: Int): Int {
        val height = heights[from] ?: return from
        val center = top(from) + height / 2f + offset
        return latestGroups.indices.minByOrNull { index ->
            val other = heights[index] ?: 0f
            abs(top(index) + other / 2f - center)
        } ?: from
    }
    val target = dragging?.let(::landing)

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Header(stringResource(R.string.settings_groups), onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.settings_groups_hint), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
            if (groups.isNotEmpty()) {
                Panel {
                    Column {
                        groups.forEachIndexed { index, group ->
                            key(group.id) {
                                val position by rememberUpdatedState(index)
                                val from = dragging
                                val draggedHeight = from?.let { heights[it] } ?: 0f
                                val shift by animateFloatAsState(
                                    when {
                                        from == null || target == null || index == from -> 0f
                                        index in (from + 1)..target -> -draggedHeight
                                        index in target until from -> draggedHeight
                                        else -> 0f
                                    },
                                    label = "group",
                                )
                                Column(
                                    Modifier
                                        .zIndex(if (index == dragging) 1f else 0f)
                                        .graphicsLayer { translationY = if (index == dragging) offset else shift }
                                        .onSizeChanged { heights[index] = it.height.toFloat() },
                                ) {
                                    if (index > 0) Divider()
                                    SettingRow(
                                        title = group.name,
                                        subtitle = pluralStringResource(R.plurals.settings_group_items, group.count.toInt(), group.count.toInt()),
                                        onClick = { editing = group },
                                        trailing = {
                                            Row {
                                                QuietButton(stringResource(R.string.settings_rename), onClick = { editing = group }, tag = "renameGroup:${group.name}")
                                                QuietButton(stringResource(R.string.settings_delete), onClick = { deleting = group }, color = Palette.danger, tag = "deleteGroup:${group.name}")
                                            }
                                        },
                                        tag = "groupRow:${group.name}",
                                        leading = if (groups.size > 1) {
                                            {
                                                Icon(
                                                    Icons.Rounded.DragHandle,
                                                    contentDescription = stringResource(R.string.settings_move_group),
                                                    tint = Palette.muted,
                                                    modifier = Modifier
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
                                                                    val fromIndex = position
                                                                    val toIndex = landing(fromIndex)
                                                                    val moved = latestGroups.getOrNull(fromIndex)?.id
                                                                    dragging = null
                                                                    offset = 0f
                                                                    if (moved != null && toIndex != fromIndex) {
                                                                        scope.launch(Dispatchers.Main.immediate) {
                                                                            runCatching { vault.moveGroup(moved, toIndex) }.onFailure { onMessage(describe(context, it)) }
                                                                        }
                                                                    }
                                                                },
                                                                onDragCancel = {
                                                                    dragging = null
                                                                    offset = 0f
                                                                },
                                                            )
                                                        }
                                                        .testTag("moveGroup:${group.name}"),
                                                )
                                            }
                                        } else {
                                            null
                                        },
                                    )
                                }
                            }
                        }
                    }
                }
            }
            Text(
                stringResource(R.string.settings_new_group_button),
                style = MaterialTheme.typography.labelLarge,
                color = Palette.accent,
                modifier = Modifier
                    .clickable(role = Role.Button, onClick = { creating = true })
                    .padding(vertical = 8.dp)
                    .testTag("newGroup"),
            )
        }
    }

    if (creating) NewGroupDialog(onDismiss = { creating = false }, onMessage = onMessage)
    editing?.let { GroupEditor(it, onDismiss = { editing = null }, onMessage = onMessage) }
    deleting?.let { GroupDeletion(it, onDone = { deleting = null }, onMessage = onMessage, onUndoable = onUndoable) }
}

@Composable
fun TrashScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var purging by remember { mutableStateOf<Entry?>(null) }
    var trashed by remember { mutableStateOf<List<Entry>?>(null) }
    var emptying by remember { mutableStateOf(false) }
    var refresh by remember { mutableIntStateOf(0) }
    val now = rememberNow()
    val entries by vault.entries.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { vault.syncSoon(0) }
    LaunchedEffect(refresh, entries) {
        runCatching { vault.trashed() }.onSuccess { trashed = it }.onFailure {
            trashed = emptyList()
            onMessage(describe(context, it))
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Header(stringResource(R.string.settings_trash), onBack)
        LazyColumn(
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.testTag("trashEntries"),
        ) {
            item(key = "head") {
                when {
                    trashed == null -> CircularProgressIndicator(Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                    trashed.orEmpty().isEmpty() -> Text(stringResource(R.string.settings_trash_is_empty), color = Palette.muted, modifier = Modifier.testTag("trashEmpty"))
                    else -> Text(
                        stringResource(R.string.settings_empty_trash),
                        style = MaterialTheme.typography.labelLarge,
                        color = Palette.danger,
                        modifier = Modifier
                            .clickable(role = Role.Button, onClick = { emptying = true })
                            .padding(vertical = 8.dp)
                            .testTag("emptyTrash"),
                    )
                }
            }
            items(trashed.orEmpty(), key = { it.id }) { entry ->
                Panel {
                    Column(Modifier.padding(14.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Avatar(entry.title, size = 36.dp, websites = entry.urls)
                            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                                Text(entry.title, color = Palette.text, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                entry.trashed?.let {
                                    val left = ((it.toLong() + TRASH_DAYS * DateUtils.DAY_IN_MILLIS - System.currentTimeMillis()) / DateUtils.DAY_IN_MILLIS).coerceAtLeast(0)
                                    Text(
                                        if (left == 0L) stringResource(R.string.settings_trash_gone_today, ago(context, it.toLong(), now))
                                        else pluralStringResource(R.plurals.settings_trash_gone_in, left.toInt(), ago(context, it.toLong(), now), left.toInt()),
                                        color = Palette.muted,
                                        style = MaterialTheme.typography.bodyMedium,
                                    )
                                }
                            }
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                            QuietButton(stringResource(R.string.settings_restore), onClick = {
                                scope.launch(Dispatchers.Main.immediate) {
                                    runCatching { vault.restore(entry.id) }.onSuccess { onMessage(resources.getString(R.string.settings_restored, entry.title)) }.onFailure { onMessage(describe(context, it)) }
                                    refresh++
                                }
                            }, tag = "restore:${entry.title}")
                            QuietButton(stringResource(R.string.settings_delete), color = Palette.danger, onClick = { purging = entry }, tag = "purge:${entry.title}")
                        }
                    }
                }
            }
        }
    }

    if (emptying) {
        Ungated {
            AlertDialog(
                onDismissRequest = { emptying = false },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.settings_empty_trash_title)) },
                text = { Text(pluralStringResource(R.plurals.settings_empty_trash_text, trashed.orEmpty().size, trashed.orEmpty().size), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        emptying = false
                        scope.launch(Dispatchers.Main.immediate) {
                            val gone = trashed.orEmpty()
                            trashed = null
                            runCatching { vault.purgeMany(gone.map { it.id }) }
                                .onSuccess { onMessage(resources.getQuantityString(R.plurals.settings_trash_emptied, it, it)) }
                                .onFailure { onMessage(describe(context, it)) }
                            refresh++
                        }
                    }, modifier = Modifier.testTag("confirmEmptyTrash")) { Text(stringResource(R.string.settings_delete_forever), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { emptying = false }) { Text(stringResource(R.string.settings_cancel)) } },
            )
        }
    }

    purging?.let { entry ->
        Ungated {
            AlertDialog(
                onDismissRequest = { purging = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(stringResource(R.string.settings_purge_title, entry.title)) },
                text = { Text(stringResource(R.string.settings_purge_text), color = Palette.muted) },
                confirmButton = {
                    TextButton(onClick = {
                        purging = null
                        scope.launch(Dispatchers.Main.immediate) {
                            runCatching { vault.purgeMany(listOf(entry.id)) }.onSuccess { onMessage(resources.getString(if (it == 0) R.string.error_not_found else R.string.settings_purged, entry.title)) }.onFailure { onMessage(describe(context, it)) }
                            refresh++
                        }
                    }, modifier = Modifier.testTag("confirmPurge")) { Text(stringResource(R.string.settings_delete_forever), color = Palette.danger) }
                },
                dismissButton = { TextButton(onClick = { purging = null }) { Text(stringResource(R.string.settings_cancel)) } },
            )
        }
    }
}

private val generatorStyles = listOf(
    Triple(Style.STRONG, R.string.generator_strong, R.string.generator_strong_hint),
    Triple(Style.WORDS, R.string.generator_words, R.string.generator_words_hint),
    Triple(Style.PIN, R.string.generator_pin, R.string.generator_pin_hint),
    Triple(Style.LETTERS, R.string.generator_letters, R.string.generator_letters_hint),
    Triple(Style.SYMBOLS, R.string.generator_symbols, R.string.generator_symbols_hint),
)

private fun generatorUnit(style: Style): Int = when (style) {
    Style.WORDS -> R.plurals.generator_words_count
    Style.PIN -> R.plurals.generator_digits
    else -> R.plurals.generator_characters
}

@Composable
private fun generatorSummary(style: Style, length: Int): String {
    val name = stringResource(generatorStyles.first { it.first == style }.second)
    return if (style == Style.STRONG) name else stringResource(R.string.settings_generator_choice, name, pluralStringResource(generatorUnit(style), length, length))
}

@Composable
fun GeneratorScreen(onBack: () -> Unit, onGenerated: () -> Unit = {}) {
    val context = LocalContext.current
    val app = TesseraApplication.of(context)
    val settings by app.settings.values.collectAsStateWithLifecycle(null)
    val scope = rememberCoroutineScope()
    val (style, length) = settings?.generator() ?: return
    var sample by remember { mutableStateOf("") }
    val recent by app.generated.items.collectAsStateWithLifecycle()
    LaunchedEffect(style, length) {
        val generated = runCatching { app.vault.generate(style, length) }.getOrDefault("")
        withContext(Dispatchers.Main.immediate) { sample = generated }
    }
    LaunchedEffect(Unit) { app.vault.refreshGeneratedList() }
    fun choose(option: Style, size: Int) {
        scope.launch(Dispatchers.Main.immediate) { app.settings.setGenerator(option, size) }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Header(stringResource(R.string.settings_generator), onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(
                sample,
                fontFamily = Mono,
                fontSize = 20.sp,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.small)
                    .background(Palette.raised)
                    .padding(18.dp)
                    .testTag("generatorSample"),
            )
            Panel {
                Column {
                    generatorStyles.forEachIndexed { index, (option, name, hint) ->
                        if (index > 0) Divider()
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .selectable(selected = style == option, role = Role.RadioButton) { if (option != style) choose(option, generatorLengths(option)?.default?.toInt() ?: 0) }
                                .padding(horizontal = 18.dp, vertical = 12.dp)
                                .testTag("generatorStyle:${option.name}"),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = style == option, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
                            Spacer(Modifier.width(14.dp))
                            Column {
                                Text(stringResource(name), style = MaterialTheme.typography.bodyLarge, color = Palette.text)
                                Spacer(Modifier.height(2.dp))
                                Text(stringResource(hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                            }
                        }
                    }
                }
            }
            generatorLengths(style)?.let { lengths ->
                val range = lengths.min.toInt()..lengths.max.toInt()
                key(style, length) {
                    val state = rememberSliderState(length.toFloat(), range.last - range.first - 1, range.first.toFloat()..range.last.toFloat())
                    Column {
                        Text(pluralStringResource(generatorUnit(style), state.value.roundToInt(), state.value.roundToInt()), color = Palette.muted, style = MaterialTheme.typography.labelLarge)
                        Slider(
                            state = state,
                            onValueChange = { state.value = it },
                            onValueChangeFinished = { choose(style, state.value.roundToInt()) },
                            colors = SliderDefaults.colors(thumbColor = Palette.accent, activeTrackColor = Palette.accent, inactiveTrackColor = Palette.outline),
                            modifier = Modifier.testTag("generatorLength"),
                        )
                    }
                }
            }
            if (recent.isNotEmpty()) {
                RecentPasswordsSection(
                    items = recent,
                    onUse = null,
                    onCopy = { item -> Clipboard.copy(context, item.password, sensitive = true) },
                    limit = 5,
                    onAll = onGenerated,
                )
            }
        }
    }
}

@Composable
fun HealthScreen(onBack: () -> Unit, onOpen: (String) -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val entries by vault.entries.collectAsStateWithLifecycle()
    var health by remember { mutableStateOf<PasswordHealth?>(null) }
    LaunchedEffect(entries) { runCatching { vault.health() }.onSuccess { health = it }.onFailure { onMessage(describe(context, it)) } }

    val listed = remember(health, entries) {
        val known = entries.associateBy { it.id }
        health?.let { found ->
            found.reused.map { group -> group.mapNotNull { known[it.id] } }.filter { it.isNotEmpty() } to found.weak.mapNotNull { known[it.id] }
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Header(stringResource(R.string.settings_health), onBack)
        LazyColumn(contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 32.dp), modifier = Modifier.testTag("healthList")) {
            if (listed == null) {
                item { CircularProgressIndicator(Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp) }
                return@LazyColumn
            }
            val (reused, weak) = listed
            if (reused.isEmpty() && weak.isEmpty()) {
                item { Text(stringResource(R.string.health_fine), color = Palette.muted, modifier = Modifier.testTag("healthFine")) }
            }
            if (reused.isNotEmpty()) {
                item { HealthHeading(stringResource(R.string.health_reused), stringResource(R.string.health_reused_hint)) }
                reused.forEachIndexed { index, group ->
                    if (index > 0) item { Spacer(Modifier.height(12.dp)) }
                    healthPanel(group, "reused", onOpen)
                }
                if (weak.isNotEmpty()) item { Spacer(Modifier.height(20.dp)) }
            }
            if (weak.isNotEmpty()) {
                item { HealthHeading(stringResource(R.string.health_weak), stringResource(R.string.health_weak_hint)) }
                healthPanel(weak, "weak", onOpen)
            }
        }
    }
}

@Composable
private fun HealthHeading(title: String, hint: String) {
    Column(Modifier.padding(bottom = 12.dp)) {
        SectionLabel(title)
        Text(hint, color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
    }
}

private fun LazyListScope.healthPanel(entries: List<Entry>, kind: String, onOpen: (String) -> Unit) {
    itemsIndexed(entries) { index, entry ->
        PanelSlice(first = index == 0, last = index == entries.lastIndex) {
            EntryChoice(entry, tag = "$kind:${entry.title}") { onOpen(entry.id) }
        }
    }
}

private const val TRASH_DAYS = 30L

@Composable
private fun themeChoice(mode: ThemeMode): String = when (mode) {
    ThemeMode.SYSTEM -> stringResource(R.string.theme_system)
    ThemeMode.LIGHT -> stringResource(R.string.theme_light)
    ThemeMode.DARK -> stringResource(R.string.theme_dark)
}

@Composable
private fun lockChoice(mode: LockAfter): String = when (mode) {
    LockAfter.LEAVE -> stringResource(R.string.settings_lock_leave)
    LockAfter.SCREEN_OFF -> stringResource(R.string.settings_lock_screen_off)
    LockAfter.RESTART -> stringResource(R.string.settings_lock_restart)
    LockAfter.ONE_HOUR -> stringResource(R.string.settings_lock_hour)
    else -> {
        val minutes = mode.minutes ?: 3
        pluralStringResource(R.plurals.settings_lock_minutes, minutes, minutes)
    }
}

@Composable
fun hiddenWaiting(info: HiddenInfo): String =
    if (info.waitingFor.isEmpty()) {
        stringResource(R.string.hidden_warning_waiting)
    } else {
        stringResource(R.string.hidden_warning_waiting_named, info.waitingFor.joinToString(", "))
    }
