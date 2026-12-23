package dev.panzer.tessera.ui.screens

import android.Manifest
import android.annotation.SuppressLint
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.Permissions
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.passwordLength
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.rememberShake
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.shaking
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@Composable
internal fun Brand(subtitle: String) {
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
    var created by rememberSaveable { mutableStateOf(false) }
    var importing by rememberSaveable { mutableStateOf(false) }
    if (created) {
        BackHandler {}
        if (importing) OnboardingImportScreen(activity) else BringPasswordsScreen(activity, onFinish = {})
        return
    }
    var choice by rememberSaveable { mutableStateOf(if (initialLink.isNullOrBlank()) Start.Choose else Start.Join) }
    LaunchedEffect(initialLink) { if (!initialLink.isNullOrBlank()) choice = Start.Join }
    if (choice != Start.Choose) BackHandler { choice = Start.Choose }
    when (choice) {
        Start.Choose -> Welcome(onCreate = { importing = false; choice = Start.Create }, onImport = { importing = true; choice = Start.Create }, onJoin = { choice = Start.Join })
        Start.Create -> CreateScreen(activity, onCreated = { created = true })
        Start.Join -> PairScreen(initialLink)
    }
}

private enum class Start { Choose, Create, Join }

@Composable
private fun Welcome(onCreate: () -> Unit, onImport: () -> Unit, onJoin: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .padding(horizontal = 24.dp, vertical = 32.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
    ) {
        Brand(stringResource(R.string.start_subtitle))
        Spacer(Modifier.height(8.dp))
        PrimaryButton(text = stringResource(R.string.start_create), onClick = onCreate, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "createVault")
        QuietButton(stringResource(R.string.start_import), onClick = onImport, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "welcomeImport")
        QuietButton(stringResource(R.string.start_join), onClick = onJoin, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "joinVault")
    }
}

@Composable
private fun CreateScreen(activity: FragmentActivity, onCreated: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var repeat by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var hiddenOpen by remember { mutableStateOf(false) }
    var hidden by remember { mutableStateOf("") }
    var hiddenRepeat by remember { mutableStateOf("") }
    var hiddenTouched by remember { mutableStateOf(false) }
    var name by rememberSaveable { mutableStateOf(Build.MODEL ?: "Phone") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val long = password.passwordLength() >= MIN_PASSWORD
    val same = repeat == password
    val hiddenSame = hiddenRepeat == hidden
    val hiddenDifferent = hidden != password
    val hiddenOk = !hiddenOpen || (hidden.passwordLength() >= MIN_PASSWORD && hiddenSame && hiddenDifferent)

    fun create() {
        if (!long || !same || !hiddenOk || busy) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.createVault(password, name.trim().ifEmpty { "Phone" }, if (hiddenOpen) hidden else null) }
                .onSuccess { onCreated() }
                .onFailure { error = describe(activity, it) }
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
        Brand(stringResource(R.string.create_subtitle))
        TesseraTextField(value = password, onValueChange = { password = it; passwordTouched = true }, label = pluralStringResource(R.plurals.create_password, MIN_PASSWORD, MIN_PASSWORD), secret = true, tag = "newPassword")
        TesseraTextField(value = repeat, onValueChange = { repeat = it; passwordTouched = true }, label = stringResource(R.string.create_repeat), secret = true, tag = "repeatPassword")
        if (repeat.isNotEmpty() && !same) Text(stringResource(R.string.create_mismatch), color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("passwordMismatch"))
        val reason = when {
            password.length < MIN_PASSWORD -> stringResource(R.string.reason_at_least_8)
            repeat.isEmpty() -> stringResource(R.string.reason_repeat_password)
            repeat != password -> null
            else -> null
        }
        DisabledReason(reason.orEmpty(), tag = "createReason", show = passwordTouched && reason != null)
        TesseraTextField(value = name, onValueChange = { name = it }, label = stringResource(R.string.start_device_name), imeAction = ImeAction.Done, onDone = { create() }, tag = "deviceName")
        QuietButton(stringResource(R.string.hidden_add_option), onClick = { hiddenOpen = !hiddenOpen }, flush = true, tag = "hiddenToggle")
        if (hiddenOpen) {
            TesseraTextField(value = hidden, onValueChange = { hidden = it; hiddenTouched = true }, label = stringResource(R.string.hidden_password), secret = true, tag = "hiddenPassword")
            TesseraTextField(value = hiddenRepeat, onValueChange = { hiddenRepeat = it; hiddenTouched = true }, label = stringResource(R.string.hidden_repeat), secret = true, tag = "hiddenRepeat")
            if (hiddenRepeat.isNotEmpty() && !hiddenSame) Text(stringResource(R.string.create_mismatch), color = Palette.danger, style = MaterialTheme.typography.bodyMedium)
            if (hidden.isNotEmpty() && !hiddenDifferent) Text(stringResource(R.string.hidden_different), color = Palette.danger, style = MaterialTheme.typography.bodyMedium)
            val hiddenReason = when {
                hidden.length < MIN_PASSWORD -> stringResource(R.string.reason_at_least_8)
                hiddenRepeat.isEmpty() -> stringResource(R.string.reason_repeat_password)
                else -> null
            }
            DisabledReason(hiddenReason.orEmpty(), tag = "hiddenReason", show = hiddenTouched && hiddenReason != null)
        }
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("createError")) }
        PrimaryButton(text = stringResource(R.string.create_button), onClick = { create() }, enabled = long && same && hiddenOk, busy = busy, tag = "create")
    }
}

private const val MIN_PASSWORD = 8

internal suspend fun keepFingerprint(activity: FragmentActivity, settings: AppSettings?) {
    val app = TesseraApplication.of(activity)
    val biometric = app.biometric
    if (settings?.biometric != true || !biometric.available || biometric.enrolled) return
    val _ = runCatching {
        val outcome = biometric.authenticate(activity, biometric.encrypter(), activity.getString(R.string.unlock_keep_biometric))
        if (outcome is Biometric.Outcome.Passed) biometric.store(outcome.cipher, app.vault.keySecret())
    }
}

@Composable
@SuppressLint("InlinedApi")
fun PairScreen(initialLink: String?) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    var linkTouched by remember { mutableStateOf(false) }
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
                .onFailure { error = describe(context, it) }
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
        Brand(stringResource(R.string.pair_subtitle))
        if (scanning) {
            QrScanner(
                onResult = { scanned ->
                    scanning = false
                    link = scanned
                    pair()
                },
                modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.large),
            )
            QuietButton(stringResource(R.string.pair_cancel_scanning), onClick = { scanning = false }, modifier = Modifier.align(Alignment.CenterHorizontally))
        } else {
            PrimaryButton(
                text = stringResource(R.string.pair_scan),
                onClick = {
                    val missing = Permissions.missing(context, Manifest.permission.CAMERA, Manifest.permission.ACCESS_LOCAL_NETWORK)
                    if (missing.isEmpty()) scanning = true else permissions.launch(missing.toTypedArray())
                },
                tag = "scan",
            )
            Row(horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Icon(Icons.Rounded.QrCodeScanner, contentDescription = null, tint = Palette.faint, modifier = Modifier.size(18.dp))
                Spacer(Modifier.size(8.dp))
                Text(stringResource(R.string.pair_or_paste), style = MaterialTheme.typography.bodyMedium, color = Palette.faint)
            }
        }
        TesseraTextField(value = link, onValueChange = { link = it; linkTouched = true }, label = stringResource(R.string.pair_link), monospace = true, tag = "link")
        DisabledReason(stringResource(R.string.reason_pair_link), tag = "pairReason", show = link.isBlank() && linkTouched)
        TesseraTextField(value = name, onValueChange = { name = it }, label = stringResource(R.string.start_device_name), imeAction = ImeAction.Done, onDone = { pair() }, tag = "deviceName")
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("pairError")) }
        PrimaryButton(text = stringResource(R.string.pair_button), onClick = { pair() }, enabled = link.isNotBlank(), busy = busy, tag = "pair")
    }
}

@Composable
fun UnlockScreen(activity: FragmentActivity) {
    val vault = TesseraApplication.of(activity).vault
    UnlockPanel(activity, stringResource(R.string.unlock_subtitle)) { vault.enter() }
}

@Composable
internal fun BiometricButton(modifier: Modifier = Modifier, onClick: () -> Unit) {
    Row(
        modifier = modifier
            .clip(MaterialTheme.shapes.small)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp)
            .testTag("fingerprint"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Fingerprint, contentDescription = null, tint = Palette.accent)
        Spacer(Modifier.size(8.dp))
        Text(stringResource(R.string.unlock_use_biometric), style = MaterialTheme.typography.labelLarge, color = Palette.accent)
    }
}

@Composable
fun UnlockPanel(activity: FragmentActivity, subtitle: String, onUnlocked: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val vault = app.vault
    val biometric = app.biometric
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var passwordTouched by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val settings by app.settings.values.collectAsStateWithLifecycle<AppSettings?>(null)
    val canUseBiometric = settings?.biometric == true && biometric.available && biometric.enrolled
    val passwordFocus = remember { FocusRequester() }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val state by lifecycle.currentStateFlow.collectAsStateWithLifecycle()
    val focused = LocalWindowInfo.current.isWindowFocused
    var offered by remember { mutableStateOf(false) }
    var retried by remember { mutableStateOf(false) }
    val throttle = rememberThrottle()
    val shake = rememberShake()
    val view = LocalView.current
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_STOP) {
                offered = false
                retried = false
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }

    fun withFingerprint() {
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val cipher = biometric.decrypter() ?: return@launch
                val outcome = biometric.authenticate(activity, cipher, activity.getString(R.string.unlock_prompt_title))
                if (outcome is Biometric.Outcome.Interrupted) {
                    if (!retried) {
                        retried = true
                        offered = false
                    }
                    return@launch
                }
                if (outcome !is Biometric.Outcome.Passed) {
                    passwordFocus.requestFocus()
                    return@launch
                }
                busy = true
                vault.unlockWith(biometric.open(outcome.cipher))
                onUnlocked()
            }.onFailure {
                error = describe(activity, it)
                if (it is uniffi.tessera.TesseraException.Rekeyed) biometric.disable()
            }
            busy = false
        }
    }

    fun withPassword() {
        if (throttle.active || busy) return
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching {
                vault.unlock(password)
                password = ""
                keepFingerprint(activity, settings)
                onUnlocked()
            }.onFailure {
                if (!throttle.adopt(it)) {
                    error = describe(activity, it)
                }
                busy = false
                shake.play(view)
            }
            busy = false
        }
    }

    LaunchedEffect(settings != null, state.isAtLeast(Lifecycle.State.RESUMED), focused, offered) {
        if (settings == null || !state.isAtLeast(Lifecycle.State.RESUMED) || !focused || offered) return@LaunchedEffect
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
            onValueChange = {
                password = it
                passwordTouched = true
                error = null
            },
            label = stringResource(R.string.unlock_password),
            modifier = Modifier.shaking(shake),
            secret = true,
            imeAction = if (throttle.active) ImeAction.None else ImeAction.Go,
            onDone = { if (password.isNotEmpty() && !throttle.active) withPassword() },
            tag = "password",
            focusRequester = passwordFocus,
        )
        val shownError = if (throttle.active) activity.getString(R.string.error_throttled, throttle.seconds) else error
        shownError?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("unlockError")) }
        DisabledReason(stringResource(R.string.reason_master_password), tag = "unlockReason", show = password.isEmpty() && passwordTouched)
        PrimaryButton(text = stringResource(R.string.unlock_button), onClick = { withPassword() }, enabled = password.isNotEmpty() && !throttle.active, busy = busy, tag = "unlock")
        if (canUseBiometric) BiometricButton(Modifier.align(Alignment.CenterHorizontally)) { withFingerprint() }
    }
}
