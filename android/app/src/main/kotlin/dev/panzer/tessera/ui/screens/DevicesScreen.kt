package dev.panzer.tessera.ui.screens

import android.graphics.Bitmap
import android.net.InetAddresses
import android.text.format.DateUtils
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Ungated
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.InviteInfo
import uniffi.tessera.PeerInfo

@Composable
fun DevicesScreen(onBack: () -> Unit, onAdd: () -> Unit, onMessage: (String) -> Unit) {
    val vault = TesseraApplication.of(LocalContext.current).vault
    val scope = rememberCoroutineScope()
    var devices by remember { mutableStateOf<List<PeerInfo>?>(null) }
    var chosen by remember { mutableStateOf<PeerInfo?>(null) }
    var revision by remember { mutableStateOf(0) }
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
            .onFailure { failed = describe(it) }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onBack, tag = "back")
            Text("Devices", style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(
                "Every device keeps a full encrypted copy and syncs with the others. Any of them can add a new device, even if all the rest are gone.",
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
            )
            PrimaryButton(text = "Add a device", onClick = onAdd, tag = "addDevice")
            Column {
                SectionLabel(devices?.let { "In this vault · ${it.size}" } ?: "In this vault")
                failed?.let { Text("Couldn't load the devices: $it", color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(bottom = 8.dp)) }
                if (devices == null && failed == null) CircularProgressIndicator(Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                if (!devices.isNullOrEmpty()) Panel {
                    Column {
                        devices.orEmpty().forEachIndexed { index, device ->
                            if (index > 0) Divider()
                            DeviceRow(device, online[device.fingerprint]) { chosen = device }
                        }
                    }
                }
            }
        }
    }

    chosen?.let { device ->
        var name by remember(device.fingerprint) { mutableStateOf(device.name) }
        var removing by remember(device.fingerprint) { mutableStateOf(false) }
        fun confirm() {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching { if (removing) vault.removeDevice(device.fingerprint) else vault.renameDevice(device.fingerprint, name.trim()) }
                    .onSuccess {
                        onMessage(if (removing) "${device.name} removed" else "Renamed to ${name.trim()}")
                        chosen = null
                        revision++
                    }
                    .onFailure { onMessage(describe(it)) }
            }
        }
        Ungated {
            AlertDialog(
                onDismissRequest = { chosen = null },
                modifier = Modifier.veiled(),
                containerColor = Palette.surface,
                title = { Text(if (removing) "Remove ${device.name}?" else device.name, color = Palette.text) },
                text = {
                    if (removing) {
                        Text("It stops syncing for good. To use it again, reset Tessera on it and add it as a new device.", color = Palette.muted)
                    } else {
                        TesseraTextField(name, { name = it }, "Name", imeAction = ImeAction.Done, onDone = { if (name.isNotBlank()) confirm() }, tag = "deviceRename")
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = { confirm() },
                        enabled = removing || name.isNotBlank(),
                        modifier = Modifier.testTag(if (removing) "confirmRemoveDevice" else "saveDeviceName"),
                    ) { Text(if (removing) "Remove" else "Save", color = if (removing) Palette.danger else Palette.accent) }
                },
                dismissButton = {
                    Row {
                        if (!device.`this`) {
                            TextButton(onClick = { removing = !removing }, modifier = Modifier.testTag("removeDevice")) {
                                Text(if (removing) "Back" else "Remove…", color = if (removing) Palette.muted else Palette.danger)
                            }
                        }
                        if (!removing) TextButton(onClick = { chosen = null }) { Text("Cancel", color = Palette.muted) }
                    }
                },
            )
        }
    }
}

@Composable
private fun DeviceRow(device: PeerInfo, answered: String?, onClick: () -> Unit) {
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
                    device.`this` -> "This phone"
                    answered != null -> "Online now"
                    seen != null -> "Synced " + ago(seen.toLong(), System.currentTimeMillis())
                    else -> "Not synced with this phone yet"
                },
                color = if (answered != null) Palette.synced else Palette.muted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.testTag("deviceStatus:${device.name}"),
            )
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
    }
}

private fun place(device: PeerInfo, answered: String?): String? {
    val published = device.addresses.firstOrNull()
    val host = published?.let(Addresses::split)?.first
    val name = host?.takeIf { !InetAddresses.isNumericAddress(it) }
    val address = answered ?: published?.takeIf { name == null }
    return listOfNotNull(name, address).joinToString(" · ").ifEmpty { null }
}

private const val PROBE_MILLIS = 10_000L

@Composable
fun AddDeviceScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var invite by remember { mutableStateOf<InviteInfo?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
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
                error = "Connect to the same Wi-Fi as the new device"
            } else {
                runCatching { vault.invite(host, name.trim().ifEmpty { null }) }
                    .onSuccess { invite = it }
                    .onFailure { error = describe(it) }
            }
            busy = false
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onBack, tag = "back")
            Text("Add a device", style = MaterialTheme.typography.titleLarge, color = Palette.text)
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            val current = invite
            joined?.let { name ->
                Text("$name joined the vault and is syncing now.", color = Palette.accent, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("deviceJoined"))
            }
            if (current == null || current.expires.toLong() <= now) {
                Text(
                    "The new device has to be on the same Wi-Fi as this phone. It gets everything from here, even if your other devices are off.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                )
                TesseraTextField(name, { name = it }, "Name of the new device, optional", tag = "newDeviceName")
                error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("inviteError")) }
                if (current != null) Text("The last code expired. Show a new one when the other device is ready.", color = Palette.warning, style = MaterialTheme.typography.bodyMedium)
                PrimaryButton(text = if (current == null) "Show the code" else "Show a new code", onClick = { create() }, busy = busy, tag = "showInvite")
            } else {
                val bitmap = remember(current.link) { qr(current.link) }
                Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(20.dp)).background(Color.White).padding(18.dp)) {
                    Image(bitmap.asImageBitmap(), contentDescription = "Pairing code", filterQuality = FilterQuality.None, modifier = Modifier.fillMaxSize().testTag("inviteCode"))
                }
                Text(
                    "Scan it in Tessera on the other phone. On a computer run this while Tessera stays open here:",
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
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
                    Text("Works once, %d:%02d left".format(left / 60, left % 60), color = Palette.muted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                    QuietButton("Copy command", onClick = {
                        Clipboard.copy(context, "tessera pair '${current.link}'", sensitive = true)
                        onMessage(Clipboard.copied("Command", true))
                    }, tag = "copyInvite")
                }
            }
        }
    }
}

private fun qr(text: String): Bitmap {
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M, EncodeHintType.MARGIN to 0))
    val bitmap = Bitmap.createBitmap(matrix.width, matrix.height, Bitmap.Config.ARGB_8888)
    for (x in 0 until matrix.width) {
        for (y in 0 until matrix.height) {
            bitmap.setPixel(x, y, if (matrix[x, y]) android.graphics.Color.BLACK else android.graphics.Color.WHITE)
        }
    }
    return bitmap
}
