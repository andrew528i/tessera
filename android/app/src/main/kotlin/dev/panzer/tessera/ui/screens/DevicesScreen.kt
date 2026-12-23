package dev.panzer.tessera.ui.screens

import android.net.InetAddresses
import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QrCode
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.rememberNow
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.InviteInfo
import uniffi.tessera.PeerInfo

@Composable
fun DevicesScreen(onBack: () -> Unit, onAdd: () -> Unit, onMessage: (String) -> Unit, onRemoved: (String) -> Unit, onChangePassword: () -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val app = TesseraApplication.of(context)
    val vault = app.vault
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    var devices by remember { mutableStateOf<List<PeerInfo>?>(null) }
    var chosen by remember { mutableStateOf<PeerInfo?>(null) }
    var removeChosen by remember { mutableStateOf(false) }
    var revision by remember { mutableIntStateOf(0) }
    var failed by remember { mutableStateOf<String?>(null) }
    var found by remember { mutableStateOf(emptyMap<String, String>()) }
    var online by remember { mutableStateOf(emptyMap<String, String>()) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { vault.nearby.devices().collect { found = it } }
    }
    LaunchedEffect(lifecycle, devices) {
        val known = devices ?: return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                online = vault.reachable(known, found)
                delay(PROBE_MILLIS)
            }
        }
    }
    LaunchedEffect(revision) {
        runCatching { vault.devices() }
            .onSuccess {
                devices = it
                failed = null
            }
            .onFailure { failed = describe(context, it) }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.devices_back), onBack, tag = "back")
            Text(stringResource(R.string.devices_title), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(
                stringResource(R.string.devices_intro),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
            )
            if (settings.deviceRemoved) Panel(Modifier.testTag("removedDeviceNote")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.devices_removed_note), color = Palette.text, style = MaterialTheme.typography.bodyMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        QuietButton(stringResource(R.string.settings_change_password), onClick = onChangePassword, tag = "changePasswordFromDevices")
                        QuietButton(stringResource(R.string.devices_dismiss), onClick = { scope.launch(Dispatchers.Main.immediate) { app.settings.setDeviceRemoved(false) } }, tag = "dismissRemovedDevice")
                    }
                }
            }
            PrimaryButton(text = stringResource(R.string.devices_add), onClick = onAdd, tag = "addDevice")
            Column {
                SectionLabel(devices?.let { stringResource(R.string.devices_in_vault_count, it.size) } ?: stringResource(R.string.devices_in_vault))
                failed?.let { Text(stringResource(R.string.devices_load_failed, it), color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(bottom = 8.dp)) }
                if (devices == null && failed == null) CircularProgressIndicator(Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                if (!devices.isNullOrEmpty()) Panel {
                    Column {
                        devices.orEmpty().forEachIndexed { index, device ->
                            if (index > 0) Divider()
                            DeviceRow(
                                device,
                                online[device.fingerprint],
                                canRemove = !vault.isHidden(),
                                onClick = {
                                    removeChosen = false
                                    chosen = device
                                },
                                onRemove = {
                                    removeChosen = true
                                    chosen = device
                                },
                            )
                        }
                    }
                }
            }
        }
    }

    chosen?.let { device ->
        var name by remember(device.fingerprint) { mutableStateOf(device.name) }
        var renameTouched by remember(device.fingerprint) { mutableStateOf(false) }
        var removing by remember(device.fingerprint) { mutableStateOf(removeChosen) }
        fun confirm() {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching { if (removing) vault.removeDevice(device.fingerprint) else vault.renameDevice(device.fingerprint, name.trim()) }
                    .onSuccess {
                        if (removing) onRemoved(device.name) else onMessage(resources.getString(R.string.devices_renamed, name.trim()))
                        chosen = null
                        revision++
                    }
                    .onFailure { onMessage(describe(context, it)) }
            }
        }
        Ungated {
            AlertDialog(
                onDismissRequest = { chosen = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(if (removing) stringResource(R.string.devices_remove_title, device.name) else device.name, color = Palette.text) },
                text = {
                    if (removing) {
                        Text(stringResource(R.string.devices_remove_text), color = Palette.muted)
                    } else {
                        Column {
                            TesseraTextField(name, { name = it; renameTouched = true }, stringResource(R.string.devices_name), imeAction = ImeAction.Done, onDone = { if (name.isNotBlank()) confirm() }, tag = "deviceRename")
                            DisabledReason(stringResource(R.string.reason_device_name), modifier = Modifier.padding(top = 8.dp), tag = "deviceNameReason", show = name.isBlank() && renameTouched)
                        }
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = { confirm() },
                        enabled = removing || name.isNotBlank(),
                        modifier = Modifier.testTag(if (removing) "confirmRemoveDevice" else "saveDeviceName"),
                    ) { Text(if (removing) stringResource(R.string.devices_remove) else stringResource(R.string.devices_save), color = if (removing) Palette.danger else Palette.accent) }
                },
                dismissButton = {
                    Row {
                        if (!device.`this` && !removeChosen && !vault.isHidden()) {
                            TextButton(onClick = { removing = !removing }, modifier = Modifier.testTag("removeDevice")) {
                                Text(if (removing) stringResource(R.string.devices_back) else stringResource(R.string.devices_remove_more), color = if (removing) Palette.muted else Palette.danger)
                            }
                        }
                        if (!removing || removeChosen) TextButton(onClick = { chosen = null }, modifier = Modifier.testTag("cancelDevice")) { Text(stringResource(R.string.devices_cancel), color = Palette.muted) }
                    }
                },
            )
        }
    }
}

@Composable
internal fun DeviceRow(device: PeerInfo, answered: String?, canRemove: Boolean, onClick: () -> Unit, onRemove: () -> Unit) {
    val context = LocalContext.current
    val now = rememberNow()
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 14.dp)
            .testTag("device:${device.name}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (device.desktop) Icons.Rounded.Computer else Icons.Rounded.Smartphone, contentDescription = null, tint = Palette.muted)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(device.name, color = Palette.text, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val seen = device.seen
            Text(
                when {
                    device.`this` -> stringResource(R.string.devices_this_phone)
                    answered != null -> stringResource(R.string.devices_online)
                    seen != null -> stringResource(R.string.devices_synced, ago(context, seen.toLong(), now))
                    else -> stringResource(R.string.devices_never_synced)
                },
                color = if (answered != null) Palette.synced else Palette.muted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.testTag("deviceStatus:${device.name}"),
            )
            device.release?.let { release ->
                Text(
                    stringResource(R.string.devices_version, release),
                    color = Palette.muted,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.testTag("deviceVersion:${device.name}"),
                )
            }
            warning(device, now)?.let { warning ->
                Text(warning, color = Palette.warning, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("deviceWarning:${device.name}"))
            }
            place(device, answered)?.let { place ->
                Text(
                    place,
                    color = Palette.faint,
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = Mono,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.testTag("devicePlace:${device.name}"),
                )
            }
        }
        if (canRemove && !device.`this` && device.silent) {
            val named = stringResource(R.string.devices_remove_named, device.name)
            QuietButton(
                stringResource(R.string.devices_remove),
                onClick = onRemove,
                modifier = Modifier.semantics { contentDescription = named },
                color = Palette.danger,
                tag = "removeStale:${device.name}",
            )
        }
    }
}

@Composable
private fun warning(device: PeerInfo, now: Long): String? {
    if (device.`this`) return null
    val update = stringResource(R.string.devices_needs_update).takeIf { device.behind || device.outdated }
    val silent = if (!device.silent) {
        null
    } else {
        device.lastSeen?.let { seen ->
            val days = ((now - seen.toLong()) / DAY_MILLIS).toInt().coerceAtLeast(1)
            pluralStringResource(R.plurals.devices_silent_days, days, days)
        } ?: stringResource(R.string.devices_silent_long)
    }
    return listOfNotNull(update, silent).joinToString(" · ").ifEmpty { null }
}

private fun place(device: PeerInfo, answered: String?): String? {
    val published = device.addresses.firstOrNull()
    val host = published?.let(Addresses::split)?.first
    val name = host?.takeIf { !InetAddresses.isNumericAddress(it) }
    val address = answered ?: published?.takeIf { name == null }
    return listOfNotNull(name, address).joinToString(" · ").ifEmpty { null }
}

private const val PROBE_MILLIS = 10_000L
private const val DAY_MILLIS = 24 * 60 * 60 * 1000L

@Composable
fun AddDeviceScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var invite by remember { mutableStateOf<InviteInfo?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var joined by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(invite) {
        val known = runCatching { vault.devices() }.getOrDefault(emptyList()).map { it.fingerprint }.toSet()
        var tick = 0
        while (invite != null) {
            now = System.currentTimeMillis()
            if (++tick % 2 == 0) {
                runCatching { vault.devices() }.getOrNull()?.firstOrNull { it.fingerprint !in known }?.let {
                    joined = it.name
                    invite = null
                }
            }
            delay(1000)
        }
    }

    fun create() {
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            val host = Addresses.wifi(context)
            if (host == null) {
                error = resources.getString(R.string.devices_same_wifi)
            } else {
                runCatching { vault.invite(host, name.trim().ifEmpty { null }) }
                    .onSuccess { invite = it }
                    .onFailure { error = describe(context, it) }
            }
            busy = false
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.devices_back), onBack, tag = "back")
            Text(stringResource(R.string.devices_add), style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            val current = invite
            joined?.let { name ->
                Text(stringResource(R.string.devices_joined, name), color = Palette.accent, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("deviceJoined"))
            }
            if (current == null || current.expires.toLong() <= now) {
                Text(
                    stringResource(R.string.devices_invite_intro),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                )
                TesseraTextField(name, { name = it }, stringResource(R.string.devices_new_name), tag = "newDeviceName")
                error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("inviteError")) }
                if (current != null) Text(stringResource(R.string.devices_invite_expired), color = Palette.warning, style = MaterialTheme.typography.bodyMedium)
                PrimaryButton(text = if (current == null) stringResource(R.string.devices_show_code) else stringResource(R.string.devices_show_new_code), onClick = { create() }, busy = busy, tag = "showInvite")
            } else {
                BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    val side = minOf(maxWidth, 300.dp)
                    QrCode(current.link, stringResource(R.string.devices_pairing_code), modifier = Modifier.padding(vertical = 8.dp).size(side), tag = "inviteCode")
                }
                Text(
                    stringResource(R.string.devices_invite_scan),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    "tessera pair '${current.link}'",
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = Mono,
                    color = Palette.text,
                    modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(Palette.raised).padding(12.dp).testTag("inviteLink"),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val left = (current.expires.toLong() - now).coerceAtLeast(0) / 1000
                    Text(stringResource(R.string.devices_invite_left, left / 60, left % 60), color = Palette.muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                    QuietButton(stringResource(R.string.devices_copy_command), onClick = {
                        Clipboard.copy(context, "tessera pair '${current.link}'", sensitive = true)
                        onMessage(Clipboard.copied(context, resources.getString(R.string.devices_command), true))
                    }, tag = "copyInvite")
                }
            }
        }
    }
}
