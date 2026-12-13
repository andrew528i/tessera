package dev.panzer.tessera.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.FingerprintsChanged
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
private fun Brand(subtitle: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
        Mark(64.dp)
        Spacer(Modifier.height(20.dp))
        Text("Tessera", style = MaterialTheme.typography.displaySmall, color = Palette.text)
        Spacer(Modifier.height(8.dp))
        Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, textAlign = TextAlign.Center)
    }
}

@Composable
fun StartScreen(activity: FragmentActivity, initialLink: String?) {
    var choice by rememberSaveable { mutableStateOf(if (initialLink.isNullOrBlank()) Start.Choose else Start.Join) }
    LaunchedEffect(initialLink) { if (!initialLink.isNullOrBlank()) choice = Start.Join }
    if (choice != Start.Choose) BackHandler { choice = Start.Choose }
    when (choice) {
        Start.Choose -> Welcome(onCreate = { choice = Start.Create }, onJoin = { choice = Start.Join }, onRestore = { choice = Start.Restore })
        Start.Create -> CreateScreen(activity)
        Start.Join -> PairScreen(initialLink)
        Start.Restore -> RestoreScreen(activity)
    }
}

private enum class Start { Choose, Create, Join, Restore }

@Composable
private fun Welcome(onCreate: () -> Unit, onJoin: () -> Unit, onRestore: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
    ) {
        Brand("Your passwords live encrypted on your own devices and sync between them directly")
        Spacer(Modifier.height(8.dp))
        PrimaryButton(text = "Create a new vault", onClick = onCreate, tag = "createVault")
        QuietButton("I already use Tessera on another device", onClick = onJoin, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "joinVault")
        QuietButton("Restore from a backup", onClick = onRestore, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "restoreVault")
    }
}

@Composable
private fun RestoreScreen(activity: FragmentActivity) {
    val app = TesseraApplication.of(activity)
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    var picked by remember { mutableStateOf<PickedBackup?>(null) }
    var password by remember { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf(Build.MODEL ?: "Phone") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    DisposableEffect(Unit) { onDispose { picked?.let { it.data.fill(0) } } }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { readBackup(activity, uri) }
                .onSuccess { backup ->
                    picked?.let { it.data.fill(0) }
                    picked = backup
                }
                .onFailure { error = describe(it) }
        }
    }

    fun restore() {
        val backup = picked ?: return
        if (busy || password.isEmpty()) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                app.vault.restoreVault(backup.data, password, name.trim().ifEmpty { "Phone" })
                keepFingerprint(activity, settings)
                app.vault.enter()
            }.onFailure { error = describe(it) }
            busy = false
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Brand("Bring back a vault from a backup file. It starts here as a new vault, and you can add your other devices to it afterwards")
        val chosen = picked
        if (chosen == null) {
            PrimaryButton(
                text = "Choose the backup file",
                onClick = {
                    app.expectingReturn = true
                    pick.launch(arrayOf("*/*"))
                },
                tag = "chooseBackup",
            )
        } else {
            Column(Modifier.testTag("pickedBackup")) {
                Text(chosen.name, style = MaterialTheme.typography.titleMedium, color = Palette.text)
                Text("Made ${backupDate(activity, chosen.created)}", style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                QuietButton("Choose another file", onClick = {
                    app.expectingReturn = true
                    pick.launch(arrayOf("*/*"))
                }, tag = "chooseAnotherBackup")
            }
            TesseraTextField(password, { password = it }, "Master password of the backup", secret = true, tag = "backupPassword")
            TesseraTextField(name, { name = it }, "Name of this phone", imeAction = ImeAction.Done, onDone = { restore() }, tag = "deviceName")
        }
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("restoreError")) }
        if (chosen != null) PrimaryButton(text = "Restore the vault", onClick = { restore() }, enabled = password.isNotEmpty(), busy = busy, tag = "restore")
    }
}

@Composable
private fun CreateScreen(activity: FragmentActivity) {
    val app = TesseraApplication.of(activity)
    val scope = rememberCoroutineScope()
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    var password by remember { mutableStateOf("") }
    var repeat by remember { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf(Build.MODEL ?: "Phone") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val long = password.length >= MIN_PASSWORD
    val same = repeat == password

    fun create() {
        if (!long || !same || busy) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                app.vault.createVault(password, name.trim().ifEmpty { "Phone" })
                keepFingerprint(activity, settings)
                app.vault.enter()
            }.onFailure { error = describe(it) }
            busy = false
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Brand("Choose a master password. It opens the vault on every device, and nobody can recover it if it is lost, so keep it somewhere safe")
        TesseraTextField(value = password, onValueChange = { password = it }, label = "Master password, at least $MIN_PASSWORD characters", secret = true, tag = "newPassword")
        TesseraTextField(value = repeat, onValueChange = { repeat = it }, label = "Repeat the master password", secret = true, tag = "repeatPassword")
        if (repeat.isNotEmpty() && !same) Text("The passwords do not match", color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("passwordMismatch"))
        TesseraTextField(value = name, onValueChange = { name = it }, label = "Name of this phone", imeAction = ImeAction.Done, onDone = { create() }, tag = "deviceName")
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("createError")) }
        PrimaryButton(text = "Create the vault", onClick = { create() }, enabled = long && same, busy = busy, tag = "create")
    }
}

private const val MIN_PASSWORD = 8

private suspend fun keepFingerprint(activity: FragmentActivity, settings: AppSettings?) {
    val app = TesseraApplication.of(activity)
    val biometric = app.biometric
    if (settings?.biometric != true || !biometric.available || biometric.enrolled) return
    runCatching {
        val outcome = biometric.authenticate(activity, biometric.encrypter(), "Keep fingerprint unlock on")
        if (outcome is Biometric.Outcome.Passed) biometric.store(outcome.cipher, app.vault.keySecret())
    }
}

@Composable
fun PairScreen(initialLink: String?) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    var name by rememberSaveable { mutableStateOf(Build.MODEL ?: "Phone") }
    var scanning by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val permissions = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { granted ->
        if (granted[Manifest.permission.CAMERA] == true) scanning = true
    }

    fun pair() {
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.pair(link, name.trim().ifEmpty { "Phone" }) }
                .onFailure { error = describe(it) }
            busy = false
        }
    }

    LaunchedEffect(initialLink) { if (!initialLink.isNullOrBlank()) link = initialLink }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Brand("Join your vault from any of your devices: run tessera device add on a computer or open Settings → Devices on a phone, then scan the code")
        if (scanning) {
            QrScanner(
                onResult = { scanned ->
                    scanning = false
                    link = scanned
                    pair()
                },
                modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.large),
            )
            QuietButton("Cancel scanning", onClick = { scanning = false }, modifier = Modifier.align(Alignment.CenterHorizontally))
        } else {
            PrimaryButton(
                text = "Scan the QR code",
                onClick = {
                    val missing = listOf(Manifest.permission.CAMERA, Manifest.permission.ACCESS_LOCAL_NETWORK)
                        .filter { ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED }
                    if (missing.isEmpty()) scanning = true else permissions.launch(missing.toTypedArray())
                },
                tag = "scan",
            )
            Row(horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Icon(Icons.Rounded.QrCodeScanner, contentDescription = null, tint = Palette.faint, modifier = Modifier.size(18.dp))
                Spacer(Modifier.size(8.dp))
                Text("or paste the link", style = MaterialTheme.typography.bodyMedium, color = Palette.faint)
            }
        }
        TesseraTextField(value = link, onValueChange = { link = it }, label = "Pairing link", monospace = true, tag = "link")
        TesseraTextField(value = name, onValueChange = { name = it }, label = "Name of this phone", imeAction = ImeAction.Done, onDone = { pair() }, tag = "deviceName")
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("pairError")) }
        PrimaryButton(text = "Pair", onClick = { pair() }, enabled = link.isNotBlank(), busy = busy, tag = "pair")
    }
}

@Composable
fun UnlockScreen(activity: FragmentActivity) {
    val vault = TesseraApplication.of(activity).vault
    UnlockPanel(activity, "Unlock with your master password") { vault.enter() }
}

@Composable
fun UnlockPanel(activity: FragmentActivity, subtitle: String, onUnlocked: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val vault = app.vault
    val biometric = app.biometric
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    val canUseBiometric = settings?.biometric == true && biometric.available && biometric.enrolled
    val passwordFocus = remember { FocusRequester() }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val state by lifecycle.currentStateFlow.collectAsState()
    var offered by remember { mutableStateOf(false) }
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_STOP) offered = false }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }

    fun withFingerprint() {
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val cipher = biometric.decrypter() ?: return@launch
                val outcome = biometric.authenticate(activity, cipher, "Unlock Tessera")
                if (outcome !is Biometric.Outcome.Passed) {
                    passwordFocus.requestFocus()
                    return@launch
                }
                busy = true
                vault.unlockWith(biometric.open(outcome.cipher))
                onUnlocked()
            }.onFailure {
                error = if (it is FingerprintsChanged) it.message else describe(it)
                if (it is uniffi.tessera.TesseraException.Rekeyed) biometric.disable()
            }
            busy = false
        }
    }

    fun withPassword() {
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                vault.unlock(password)
                password = ""
                keepFingerprint(activity, settings)
                onUnlocked()
            }.onFailure { error = describe(it) }
            busy = false
        }
    }

    LaunchedEffect(settings != null, state.isAtLeast(Lifecycle.State.RESUMED), offered) {
        if (settings == null || !state.isAtLeast(Lifecycle.State.RESUMED) || offered) return@LaunchedEffect
        offered = true
        if (canUseBiometric) withFingerprint() else passwordFocus.requestFocus()
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .imePadding()
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
    ) {
        Brand(subtitle)
        Spacer(Modifier.height(8.dp))
        TesseraTextField(
            value = password,
            onValueChange = { password = it },
            label = "Master password",
            secret = true,
            imeAction = ImeAction.Go,
            onDone = { if (password.isNotEmpty()) withPassword() },
            tag = "password",
            focusRequester = passwordFocus,
        )
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("unlockError")) }
        PrimaryButton(text = "Unlock", onClick = { withPassword() }, enabled = password.isNotEmpty(), busy = busy, tag = "unlock")
        if (canUseBiometric) {
            Row(horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Icon(Icons.Rounded.Fingerprint, contentDescription = null, tint = Palette.accent)
                QuietButton("Use fingerprint", onClick = { withFingerprint() }, tag = "fingerprint")
            }
        }
    }
}
