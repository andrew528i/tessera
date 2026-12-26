package dev.panzer.tessera.ui.screens

import android.Manifest
import android.annotation.SuppressLint
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.CoreMessages
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.LocalNetwork
import dev.panzer.tessera.data.Permissions
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QrCode
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tessera.CodeOwner
import uniffi.tessera.GuestInfo
import uniffi.tessera.GuestStage
import uniffi.tessera.InviteInfo
import uniffi.tessera.JoinInfo
import uniffi.tessera.JoinNote
import uniffi.tessera.JoinStage
import uniffi.tessera.NetworkObstacle
import uniffi.tessera.PeerInfo

private enum class Way { Scan, Show, Link }

private const val POLL_MILLIS = 700L
private const val RENEW_MILLIS = 30_000L
private const val QUIET_MILLIS = 40_000L

private val LocalCentered = compositionLocalOf { false }

@Composable
private fun textAlign(): TextAlign = if (LocalCentered.current) TextAlign.Center else TextAlign.Start

@Composable
internal fun PairingPage(title: String, centered: Boolean, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.devices_back), onBack, tag = "back")
            Text(title, style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.padding(top = 8.dp, end = 16.dp, bottom = 8.dp))
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            CompositionLocalProvider(LocalCentered provides centered) {
                Column(
                    Modifier.verticalScroll(rememberScrollState()).heightIn(min = maxHeight).fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 32.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp, if (centered) Alignment.CenterVertically else Alignment.Top),
                    content = content,
                )
            }
        }
    }
}

@Composable
private fun edge(): Alignment.Horizontal = if (LocalCentered.current) Alignment.CenterHorizontally else Alignment.Start

@Composable
private fun ColumnScope.Choices(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.align(edge()).width(IntrinsicSize.Max), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
}

@Composable
private fun Said(text: String, color: Color = Palette.muted, tag: String = "") {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = color, textAlign = textAlign(), modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag(tag))
}

@Composable
private fun Headline(text: String, tag: String, color: Color = Palette.text) {
    Text(text, style = MaterialTheme.typography.titleLarge, color = color, textAlign = textAlign(), modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag(tag))
}

@Composable
private fun ColumnScope.Code(link: String, tag: String) {
    BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        QrCode(link, stringResource(R.string.devices_pairing_code), modifier = Modifier.padding(vertical = 8.dp).size(minOf(maxWidth, 320.dp)), tag = tag)
    }
}

@Composable
@SuppressLint("InlinedApi")
private fun ColumnScope.NetworkHint(obstacle: NetworkObstacle, scanned: Boolean) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val asking = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted && activity?.shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_LOCAL_NETWORK) == false) Grants(context).appInfo()
    }
    val said = when (obstacle) {
        NetworkObstacle.MOBILE_DATA -> R.string.hint_mobile_data
        NetworkObstacle.NO_NETWORK -> R.string.hint_no_network
        NetworkObstacle.NOT_ALLOWED -> R.string.hint_not_allowed
        NetworkObstacle.OTHER_NETWORK -> R.string.hint_other_network
        NetworkObstacle.NO_ANSWER -> R.string.hint_no_answer
    }
    val silent = obstacle == NetworkObstacle.OTHER_NETWORK || obstacle == NetworkObstacle.NO_ANSWER
    Panel(Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("networkHint")) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(said), style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag("hint:$obstacle"))
            if (silent) {
                Text(stringResource(R.string.hint_check), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                val vpn = LocalNetwork.state(context).vpn
                val reasons = listOfNotNull(
                    R.string.hint_reason_vpn_here.takeIf { vpn && obstacle == NetworkObstacle.NO_ANSWER },
                    R.string.hint_reason_network,
                    R.string.hint_reason_vpn_here.takeIf { vpn && obstacle == NetworkObstacle.OTHER_NETWORK },
                    R.string.hint_reason_vpn_there,
                    R.string.hint_reason_firewall.takeIf { obstacle == NetworkObstacle.NO_ANSWER },
                )
                reasons.forEach { Text("•  " + stringResource(it), style = MaterialTheme.typography.bodyMedium, color = Palette.text) }
                Text(stringResource(R.string.hint_cable), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            } else if (scanned) {
                Text(stringResource(R.string.hint_goes_on), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            }
            if (obstacle == NetworkObstacle.NOT_ALLOWED) {
                PrimaryButton(text = stringResource(R.string.hint_allow), onClick = { asking.launch(Manifest.permission.ACCESS_LOCAL_NETWORK) }, tag = "hintAllow")
            } else {
                OutlinedButton(stringResource(R.string.hint_open_wifi), onClick = { LocalNetwork.choose(context) }, tag = "hintWifi")
            }
        }
    }
}

@Composable
private fun rememberMissing(): NetworkObstacle? {
    val vault = TesseraApplication.of(LocalContext.current).vault
    var missing by remember { mutableStateOf<NetworkObstacle?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            missing = vault.networkMissing()
            delay(2 * POLL_MILLIS)
        }
    }
    return missing
}

@Composable
private fun ColumnScope.Working() {
    CircularProgressIndicator(Modifier.size(32.dp).align(Alignment.CenterHorizontally), color = Palette.accent, strokeWidth = 3.dp)
}

@Composable
@SuppressLint("InlinedApi")
private fun rememberScanning(onDenied: () -> Unit, onReady: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        if (Permissions.missing(context, Manifest.permission.CAMERA).isEmpty()) onReady() else onDenied()
    }
    return {
        val missing = Permissions.missing(context, Manifest.permission.CAMERA, Manifest.permission.ACCESS_LOCAL_NETWORK)
        if (missing.isEmpty()) onReady() else launcher.launch(missing.toTypedArray())
    }
}

@Composable
private fun ColumnScope.Scanner(text: String, round: Int, onResult: (String) -> Unit, onCancel: () -> Unit) {
    Said(text, tag = "scanText")
    androidx.compose.runtime.key(round) {
        QrScanner(onResult = onResult, modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.large).testTag("scanner"))
    }
    QuietButton(stringResource(R.string.pair_cancel_scanning), onClick = onCancel, flush = true, tag = "cancelScan")
}

@Composable
fun JoinScreen(initialLink: String?, onBack: () -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var way by rememberSaveable { mutableStateOf(if (initialLink.isNullOrBlank()) Way.Scan else Way.Link) }
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    var linkTouched by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var round by remember { mutableIntStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var join by remember { mutableStateOf<JoinInfo?>(null) }
    var pairing by remember { mutableStateOf<Job?>(null) }
    val missing = rememberMissing()
    val startScanning = rememberScanning(onDenied = { error = resources.getString(R.string.edit_camera_off_explanation) }) {
        error = null
        scanning = true
    }

    fun pair() {
        busy = true
        error = null
        pairing = scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val newDevice = vault.codeOwner(link) == CodeOwner.NEW_DEVICE
                while (!newDevice && vault.networkMissing() != null) delay(POLL_MILLIS)
                vault.followNetwork()
                if (newDevice) error = resources.getString(R.string.join_other_new_device)
                else vault.pair(link, phoneName())
            }.onFailure {
                if (it is CancellationException) throw it
                error = describe(context, it)
            }
            busy = false
            round++
        }
    }

    LaunchedEffect(initialLink) {
        if (!initialLink.isNullOrBlank()) {
            link = initialLink
            way = Way.Link
        }
    }
    val leave = {
        pairing?.cancel()
        busy = false
        if (scanning) scanning = false else if (way == Way.Scan) onBack() else way = Way.Scan
        error = null
    }
    BackHandler(onBack = leave)
    if (way == Way.Show) {
        LaunchedEffect(Unit) {
            runCatching { vault.joinStart(phoneName()) }.onFailure { error = describe(context, it) }
            var found = emptyMap<String, String>()
            val looking = launch { runCatching { vault.nearby.hosts().collect { found = it } } }
            while (error == null) {
                val seen = runCatching { vault.joinStatus(found) }.onFailure { error = describe(context, it) }.getOrNull() ?: break
                join = seen
                if (seen.stage == JoinStage.JOINED) {
                    looking.cancel()
                    vault.joined()
                    break
                }
                delay(POLL_MILLIS)
            }
        }
        DisposableEffect(Unit) {
            onDispose {
                if (join?.stage != JoinStage.JOINED) vault.joinStop()
                join = null
            }
        }
    }

    val arriving = join?.stage == JoinStage.CONFIRM || join?.stage == JoinStage.COPYING || join?.stage == JoinStage.JOINED
    PairingPage(stringResource(R.string.join_title), centered = busy && scanning || way == Way.Show && (arriving || missing != null), leave) {
        when {
            way == Way.Show -> Shown(join, error, missing, onRenew = { scope.launch(Dispatchers.Main.immediate) { vault.joinRenew() } }, onStartOver = { way = Way.Scan })
            busy && scanning -> {
                missing?.let { NetworkHint(it, scanned = true) } ?: Said(stringResource(R.string.join_connecting), tag = "joinConnecting")
                Working()
            }
            scanning -> {
                Scanner(
                    stringResource(R.string.join_scan_text),
                    round,
                    onResult = { scanned ->
                        link = scanned
                        pair()
                    },
                    onCancel = { scanning = false },
                )
                error?.let { Said(it, Palette.danger, "pairError") }
            }
            way == Way.Link -> {
                Said(stringResource(R.string.join_link_text))
                missing?.let { NetworkHint(it, scanned = busy) }
                TesseraTextField(value = link, onValueChange = { link = it; linkTouched = true; error = null }, label = stringResource(R.string.pair_link), monospace = true, imeAction = ImeAction.Done, onDone = { if (link.isNotBlank()) pair() }, tag = "link")
                DisabledReason(stringResource(R.string.reason_pair_link), tag = "pairReason", show = link.isBlank() && linkTouched)
                error?.let { Said(it, Palette.danger, "pairError") }
                PrimaryButton(text = stringResource(R.string.join_button), onClick = { if (link.isBlank()) linkTouched = true else pair() }, busy = busy, tag = "pair")
            }
            else -> {
                Said(stringResource(R.string.join_text), tag = "joinText")
                error?.let { Said(it, Palette.danger, "pairError") }
                Choices {
                    PrimaryButton(text = stringResource(R.string.join_scan), onClick = startScanning, modifier = Modifier.fillMaxWidth(), tag = "scan")
                    OutlinedButton(stringResource(R.string.join_show), onClick = { error = null; way = Way.Show }, modifier = Modifier.fillMaxWidth(), tag = "joinShow")
                }
                QuietButton(stringResource(R.string.join_use_link), onClick = { error = null; way = Way.Link }, flush = true, tag = "joinUseLink")
            }
        }
    }
}

@Composable
private fun ColumnScope.Shown(join: JoinInfo?, error: String?, missing: NetworkObstacle?, onRenew: () -> Unit, onStartOver: () -> Unit) {
    val context = LocalContext.current
    if (error != null) {
        Said(error, Palette.danger, "joinError")
        return
    }
    val host = join?.host.orEmpty()
    if (missing != null && (join == null || join.stage == JoinStage.WAITING || join.stage == JoinStage.NO_NETWORK)) {
        NetworkHint(missing, scanned = false)
        return
    }
    var quiet by remember { mutableStateOf(false) }
    if (join?.stage == JoinStage.WAITING) LaunchedEffect(Unit) {
        delay(QUIET_MILLIS)
        quiet = true
    }
    when (join?.stage) {
        null -> Working()
        JoinStage.WAITING -> {
            when (val note = join.note) {
                JoinNote.Declined -> Said(stringResource(R.string.join_declined), Palette.warning, "joinNote")
                JoinNote.Lost -> Said(stringResource(R.string.join_lost), Palette.warning, "joinNote")
                is JoinNote.Failed -> Said(CoreMessages.describe(context, note.detail), Palette.warning, "joinNote")
                null -> {}
            }
            Said(stringResource(R.string.join_show_text), Palette.text, "joinShowText")
            join.link?.let { Code(it, "joinCode") }
            Said(stringResource(if (quiet) R.string.join_nothing_yet else R.string.join_same_network), if (quiet) Palette.warning else Palette.muted, "joinHelp")
        }
        JoinStage.NO_NETWORK -> Said(stringResource(R.string.join_no_network), Palette.warning, "joinNoNetwork")
        JoinStage.EXPIRED -> {
            Said(stringResource(R.string.join_expired))
            PrimaryButton(text = stringResource(R.string.devices_show_new_code), onClick = onRenew, modifier = Modifier.align(edge()), tag = "joinRenew")
        }
        JoinStage.CONFIRM -> {
            Headline(stringResource(R.string.join_confirm, host), "joinConfirm")
            Said(stringResource(R.string.join_confirm_text, host))
            Working()
            QuietButton(stringResource(R.string.join_not_yours), onClick = onStartOver, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "joinStartOver")
        }
        JoinStage.COPYING, JoinStage.JOINED -> {
            Headline(stringResource(R.string.join_copying, host), "joinCopying")
            Said(stringResource(R.string.guest_keep_open))
            Working()
        }
    }
}

@Composable
fun AddDeviceScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var way by remember { mutableStateOf(Way.Scan) }
    var scanning by remember { mutableStateOf(false) }
    var round by remember { mutableIntStateOf(0) }
    var link by remember { mutableStateOf("") }
    var linkTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var invite by remember { mutableStateOf<InviteInfo?>(null) }
    var joined by remember { mutableStateOf<PeerInfo?>(null) }
    var guest by remember { mutableStateOf<GuestInfo?>(null) }
    var obstacle by remember { mutableStateOf<NetworkObstacle?>(null) }
    var unsigned by remember { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(Unit) { unsigned = runCatching { vault.needsPasswordOnce() }.getOrDefault(false) }
    val missing = rememberMissing()
    val startScanning = rememberScanning(onDenied = { error = resources.getString(R.string.edit_camera_off_explanation) }) {
        error = null
        scanning = true
    }

    fun expect(text: String) {
        if (busy) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                vault.expectGuest(text)
                obstacle = vault.guestObstacle()
                guest = vault.guest()
                scanning = false
            }.onFailure {
                Diagnostics.log("pairing", "the scanned code was not accepted", it)
                error = describe(context, it)
            }
            busy = false
            round++
        }
    }

    fun drop(refused: Boolean) {
        if (guest != null) vault.stopGuest(refused)
        guest = null
    }

    if (guest != null) {
        LaunchedEffect(Unit) {
            while (true) {
                delay(POLL_MILLIS)
                runCatching { vault.followNetwork() }
                obstacle = vault.guestObstacle()
                vault.guest()?.let { guest = it }
            }
        }
    }
    val stage = guest?.stage
    LaunchedEffect(stage) { if (stage != null) Diagnostics.log("pairing", "the new device is $stage") }
    DisposableEffect(Unit) { onDispose { drop(refused = false) } }
    if (way == Way.Show && guest == null && joined == null) {
        LaunchedEffect(Unit) {
            val known = runCatching { vault.devices() }.getOrDefault(emptyList()).map { it.fingerprint }.toSet()
            while (joined == null) {
                val now = System.currentTimeMillis()
                if (invite.let { it == null || it.expires.toLong() - now < RENEW_MILLIS }) {
                    val host = Addresses.wifi(context)
                    if (host == null) {
                        invite = null
                        error = resources.getString(R.string.devices_same_wifi)
                    } else {
                        runCatching { vault.invite(host, null) }
                            .onSuccess {
                                invite = it
                                error = null
                            }
                            .onFailure { error = describe(context, it) }
                    }
                }
                delay(2 * POLL_MILLIS)
                joined = runCatching { vault.devices() }.getOrNull()?.firstOrNull { it.fingerprint !in known }
            }
        }
    }
    val leave = {
        error = null
        when {
            guest != null || joined != null -> {
                drop(refused = true)
                onBack()
            }
            scanning -> scanning = false
            way != Way.Scan -> way = Way.Scan
            else -> onBack()
        }
    }
    BackHandler(onBack = leave)

    PairingPage(stringResource(R.string.devices_add), centered = guest != null || joined != null, leave) {
        val current = guest
        val added = joined
        when {
            unsigned == null -> Working()
            unsigned == true -> PasswordOnce(LocalActivity.current as FragmentActivity) { unsigned = false }
            current != null -> Guest(
                current,
                obstacle,
                error,
                onAnswer = { allow ->
                    scope.launch(Dispatchers.Main.immediate) {
                        runCatching { vault.answerGuest(allow) }.onFailure {
                            Diagnostics.log("pairing", "the answer to the new device failed", it)
                            error = describe(context, it)
                        }
                        if (allow) vault.guest()?.let { guest = it } else onBack()
                    }
                },
                onAgain = {
                    drop(refused = false)
                    startScanning()
                },
                onDone = onBack,
            )
            added != null -> {
                Headline(stringResource(R.string.guest_added, added.name), "deviceJoined", Palette.synced)
                Said(stringResource(R.string.guest_added_text, added.name))
                Twin(added.fingerprint)
                PrimaryButton(text = stringResource(R.string.guest_done), onClick = onBack, modifier = Modifier.align(edge()), tag = "guestDone")
            }
            scanning -> {
                missing?.let { NetworkHint(it, scanned = false) }
                Scanner(stringResource(R.string.guest_scan_text), round, onResult = ::expect, onCancel = { scanning = false; error = null })
                if (busy) Working()
                error?.let { Said(it, Palette.danger, "scanError") }
            }
            way == Way.Show -> {
                Said(stringResource(R.string.guest_show_text), Palette.text)
                error?.let { Said(it, Palette.danger, "inviteError") }
                invite?.let { shown ->
                    Code(shown.link, "inviteCode")
                    Said(stringResource(R.string.join_same_network))
                    QuietButton(stringResource(R.string.guest_copy_link), onClick = {
                        Clipboard.copy(context, shown.link, sensitive = true)
                        onMessage(Clipboard.copied(context, resources.getString(R.string.pair_link), true))
                    }, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "copyInvite")
                } ?: if (error == null) Working() else Unit
            }
            way == Way.Link -> {
                Said(stringResource(R.string.guest_link_text))
                TesseraTextField(value = link, onValueChange = { link = it; error = null }, label = stringResource(R.string.pair_link), monospace = true, tag = "guestLink")
                error?.let { Said(it, Palette.danger, "scanError") }
                DisabledReason(stringResource(R.string.reason_guest_link), tag = "guestLinkReason", show = link.isBlank() && linkTouched)
                PrimaryButton(text = stringResource(R.string.setup_continue), onClick = { if (link.isBlank()) linkTouched = true else expect(link) }, busy = busy, tag = "guestLinkSubmit")
            }
            else -> {
                Said(stringResource(R.string.guest_text), tag = "guestText")
                missing?.let { NetworkHint(it, scanned = false) }
                error?.let { Said(it, Palette.danger, "scanError") }
                Choices {
                    PrimaryButton(text = stringResource(R.string.guest_scan), onClick = startScanning, modifier = Modifier.fillMaxWidth(), tag = "guestScan")
                    OutlinedButton(stringResource(R.string.guest_show), onClick = { error = null; way = Way.Show }, modifier = Modifier.fillMaxWidth(), tag = "showInvite")
                }
                QuietButton(stringResource(R.string.join_use_link), onClick = { error = null; way = Way.Link }, flush = true, tag = "guestUseLink")
            }
        }
    }
}

@Composable
private fun ColumnScope.Twin(added: String) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var twin by remember { mutableStateOf<PeerInfo?>(null) }
    var said by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(added) {
        while (twin == null && said == null) {
            val devices = runCatching { vault.devices() }.getOrDefault(emptyList())
            val older = devices.firstOrNull { it.fingerprint == added }?.twin
            twin = devices.firstOrNull { it.fingerprint == older }
            delay(2 * POLL_MILLIS)
        }
    }
    said?.takeIf { it.isNotEmpty() }?.let { Said(it, tag = "twinSaid") }
    val old = twin ?: return
    if (said != null) return
    Said(stringResource(R.string.twin_question, old.name), Palette.text, "twinQuestion")
    OutlinedButton(
        stringResource(R.string.twin_remove),
        onClick = {
            scope.launch(Dispatchers.Main.immediate) {
                runCatching { vault.removeDevice(old.fingerprint) }.onSuccess { said = resources.getString(R.string.twin_removed, old.name) }.onFailure { said = describe(context, it) }
            }
        },
        modifier = Modifier.align(edge()),
        tag = "twinRemove",
    )
    QuietButton(stringResource(R.string.twin_keep), onClick = { said = "" }, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "twinKeep")
}

@Composable
private fun ColumnScope.Guest(guest: GuestInfo, obstacle: NetworkObstacle?, error: String?, onAnswer: (Boolean) -> Unit, onAgain: () -> Unit, onDone: () -> Unit) {
    if (obstacle != null) {
        NetworkHint(obstacle, scanned = true)
        Working()
        return
    }
    val name = guest.name
    val title = when (guest.stage) {
        GuestStage.ASKING -> stringResource(R.string.guest_ask, name)
        GuestStage.CONNECTING -> if (name.isEmpty()) stringResource(R.string.guest_connecting_new) else stringResource(R.string.guest_connecting, name)
        GuestStage.UNREACHABLE -> if (name.isEmpty()) stringResource(R.string.guest_unreachable_new) else stringResource(R.string.guest_unreachable, name)
        GuestStage.COPYING -> stringResource(R.string.guest_copying, name)
        GuestStage.JOINED -> stringResource(R.string.guest_added, name)
        GuestStage.DECLINED -> stringResource(R.string.guest_declined, name)
        GuestStage.TAKEN -> stringResource(R.string.guest_taken)
        GuestStage.CANCELLED -> stringResource(R.string.guest_cancelled, name)
        GuestStage.LOST -> stringResource(R.string.guest_lost, name)
        GuestStage.EXPIRED -> stringResource(R.string.guest_expired)
    }
    val known = stringResource(R.string.guest_known, name)
    val blocked = stringResource(R.string.guest_blocked, name)
    val text = when (guest.stage) {
        GuestStage.ASKING -> stringResource(if (guest.desktop) R.string.guest_ask_computer else R.string.guest_ask_phone)
        GuestStage.CONNECTING, GuestStage.COPYING -> stringResource(R.string.guest_keep_open)
        GuestStage.UNREACHABLE -> stringResource(R.string.guest_unreachable_text).let { if (guest.known) "$known $it" else it }
        GuestStage.JOINED -> stringResource(R.string.guest_added_text, name)
        GuestStage.TAKEN -> stringResource(R.string.guest_taken_text)
        GuestStage.CANCELLED, GuestStage.EXPIRED -> stringResource(R.string.guest_again_text)
        GuestStage.LOST -> stringResource(R.string.guest_lost_text)
        GuestStage.DECLINED -> null
    }
    Icon(if (guest.desktop) Icons.Rounded.Computer else Icons.Rounded.Smartphone, contentDescription = null, tint = Palette.muted, modifier = Modifier.size(40.dp).align(Alignment.CenterHorizontally))
    Headline(title, "guestTitle", if (guest.stage == GuestStage.JOINED) Palette.synced else Palette.text)
    text?.let { Said(it, tag = "guestMessage") }
    if (guest.stage == GuestStage.JOINED) {
        if (guest.reached == false) Said(blocked, Palette.faint, "guestBlocked")
        Twin(guest.fingerprint)
    }
    error?.let { Said(it, Palette.danger, "guestError") }
    when (guest.stage) {
        GuestStage.ASKING -> {
            Choices {
                PrimaryButton(text = stringResource(R.string.guest_allow), onClick = { onAnswer(true) }, modifier = Modifier.fillMaxWidth(), tag = "guestAllow")
                OutlinedButton(stringResource(R.string.guest_refuse), onClick = { onAnswer(false) }, modifier = Modifier.fillMaxWidth(), color = Palette.muted, tag = "guestRefuse")
            }
        }
        GuestStage.CONNECTING, GuestStage.COPYING, GuestStage.UNREACHABLE, GuestStage.LOST -> Working()
        GuestStage.JOINED -> PrimaryButton(text = stringResource(R.string.guest_done), onClick = onDone, modifier = Modifier.align(edge()), tag = "guestDone")
        GuestStage.TAKEN, GuestStage.CANCELLED, GuestStage.EXPIRED, GuestStage.DECLINED ->
            PrimaryButton(text = stringResource(R.string.guest_scan_again), onClick = onAgain, modifier = Modifier.align(edge()), tag = "guestAgain")
    }
}
