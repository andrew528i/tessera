package dev.panzer.tessera.ui.screens

import android.net.Uri
import android.os.Build
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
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
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.data.passwordLength
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.OutlinedButton
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.rememberShake
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.shaking
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.TesseraException
import uniffi.tessera.passwordStrength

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

private enum class Start { Choose, Create, Move, Import, Join, Restore }

private object StartDraft {
    var password by mutableStateOf("")
    var repeat by mutableStateOf("")
    var hiddenOpen by mutableStateOf(false)
    var hidden by mutableStateOf("")
    var hiddenRepeat by mutableStateOf("")
    var backupPassword by mutableStateOf("")

    fun clear() {
        password = ""
        repeat = ""
        closeHidden()
        backupPassword = ""
    }

    fun closeHidden() {
        hiddenOpen = false
        hidden = ""
        hiddenRepeat = ""
    }
}

@Composable
fun StartScreen(activity: FragmentActivity, initialLink: String?) {
    var choice by rememberSaveable { mutableStateOf(if (initialLink.isNullOrBlank()) Start.Choose else Start.Join) }
    LaunchedEffect(initialLink) { if (!initialLink.isNullOrBlank()) choice = Start.Join }
    DisposableEffect(Unit) { onDispose { if (activity.isFinishing) StartDraft.clear() } }
    val back = {
        StartDraft.clear()
        choice = Start.Choose
    }
    when (choice) {
        Start.Choose -> Welcome { choice = it }
        Start.Create -> CreateScreen(importing = false, onBack = back) { enterNewVault(activity) }
        Start.Move -> CreateScreen(importing = true, onBack = back) { choice = Start.Import }
        Start.Import -> OnboardingImportScreen(activity)
        Start.Join -> JoinScreen(initialLink, onBack = back)
        Start.Restore -> RestoreScreen(onBack = back) { enterNewVault(activity) }
    }
}

@Composable
private fun Welcome(onChoose: (Start) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .heightIn(min = maxHeight)
                .padding(horizontal = 24.dp, vertical = 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterVertically),
        ) {
            Brand(stringResource(R.string.start_subtitle))
            Spacer(Modifier.height(8.dp))
            Column(Modifier.width(IntrinsicSize.Max), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                PrimaryButton(text = stringResource(R.string.start_create), onClick = { onChoose(Start.Create) }, modifier = Modifier.fillMaxWidth(), tag = "createVault")
                OutlinedButton(stringResource(R.string.start_join), onClick = { onChoose(Start.Join) }, modifier = Modifier.fillMaxWidth(), tag = "joinVault")
                OutlinedButton(stringResource(R.string.start_restore), onClick = { onChoose(Start.Restore) }, modifier = Modifier.fillMaxWidth(), tag = "restoreVault")
            }
            QuietButton(stringResource(R.string.start_import), onClick = { onChoose(Start.Move) }, tag = "welcomeImport")
        }
    }
}

@Composable
private fun CreateScreen(importing: Boolean, onBack: () -> Unit, onCreated: suspend () -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    val draft = StartDraft
    var tried by remember { mutableStateOf(false) }
    var hiddenTried by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val passwordFocus = remember { FocusRequester() }
    val repeatFocus = remember { FocusRequester() }
    val hiddenFocus = remember { FocusRequester() }
    val hiddenRepeatFocus = remember { FocusRequester() }

    fun unfinished(): FocusRequester? = when {
        draft.password.passwordLength() < MIN_PASSWORD -> passwordFocus
        draft.repeat != draft.password -> repeatFocus
        !draft.hiddenOpen -> null
        draft.hidden.passwordLength() < MIN_PASSWORD || draft.hidden == draft.password -> hiddenFocus
        draft.hiddenRepeat != draft.hidden -> hiddenRepeatFocus
        else -> null
    }

    fun create() {
        if (busy) return
        tried = true
        hiddenTried = true
        error = null
        val field = unfinished()
        if (field != null) {
            field.requestFocus()
            return
        }
        busy = true
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.createVault(draft.password, phoneName(), if (draft.hiddenOpen) draft.hidden else null) }
                .onSuccess {
                    draft.clear()
                    onCreated()
                }
                .onFailure {
                    error = describe(context, it)
                    busy = false
                }
        }
    }

    val leave = { if (!busy) onBack() }
    BackHandler(onBack = leave)
    LaunchedEffect(Unit) { passwordFocus.requestFocus() }
    LaunchedEffect(draft.hiddenOpen) { if (draft.hiddenOpen) hiddenFocus.requestFocus() }

    PairingPage(stringResource(if (importing) R.string.create_title_import else R.string.create_title), centered = false, leave) {
        Text(stringResource(R.string.create_subtitle), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
        TesseraTextField(
            value = draft.password,
            onValueChange = { draft.password = it },
            label = stringResource(R.string.backup_master_password),
            secret = true,
            tag = "newPassword",
            focusRequester = passwordFocus,
            problem = when {
                draft.password.isEmpty() -> stringResource(R.string.create_missing).takeIf { tried }
                draft.password.passwordLength() < MIN_PASSWORD -> stringResource(R.string.core_master_password_short)
                else -> null
            },
            insist = tried,
            supporting = { Strength(draft.password) },
        )
        TesseraTextField(
            value = draft.repeat,
            onValueChange = { draft.repeat = it },
            label = stringResource(R.string.create_repeat),
            secret = true,
            imeAction = if (draft.hiddenOpen) ImeAction.Next else ImeAction.Done,
            onDone = { create() },
            tag = "repeatPassword",
            focusRequester = repeatFocus,
            problem = when {
                draft.repeat.isEmpty() -> stringResource(R.string.create_again).takeIf { tried }
                draft.repeat != draft.password -> stringResource(R.string.create_mismatch)
                else -> null
            },
            insist = tried,
        )
        QuietButton(
            stringResource(if (draft.hiddenOpen) R.string.hidden_remove_option else R.string.hidden_add_option),
            onClick = {
                hiddenTried = false
                if (draft.hiddenOpen) draft.closeHidden() else draft.hiddenOpen = true
            },
            flush = true,
            icon = if (draft.hiddenOpen) Icons.Rounded.Remove else Icons.Rounded.Add,
            tag = "hiddenToggle",
        )
        if (draft.hiddenOpen) {
            Text(stringResource(R.string.hidden_intro), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            TesseraTextField(
                value = draft.hidden,
                onValueChange = { draft.hidden = it },
                label = stringResource(R.string.hidden_space_password),
                secret = true,
                tag = "hiddenPassword",
                focusRequester = hiddenFocus,
                problem = when {
                    draft.hidden.isEmpty() -> stringResource(R.string.hidden_missing).takeIf { hiddenTried }
                    draft.hidden.passwordLength() < MIN_PASSWORD -> stringResource(R.string.hidden_short)
                    draft.hidden == draft.password -> stringResource(R.string.hidden_different)
                    else -> null
                },
                insist = hiddenTried,
            )
            TesseraTextField(
                value = draft.hiddenRepeat,
                onValueChange = { draft.hiddenRepeat = it },
                label = stringResource(R.string.hidden_space_repeat),
                secret = true,
                imeAction = ImeAction.Done,
                onDone = { create() },
                tag = "hiddenRepeat",
                focusRequester = hiddenRepeatFocus,
                problem = when {
                    draft.hiddenRepeat.isEmpty() -> stringResource(R.string.hidden_again).takeIf { hiddenTried }
                    draft.hiddenRepeat != draft.hidden -> stringResource(R.string.create_mismatch)
                    else -> null
                },
                insist = hiddenTried,
            )
        }
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("createError")) }
        PrimaryButton(text = stringResource(if (importing) R.string.create_button_import else R.string.create_button), onClick = { create() }, busy = busy, tag = "create")
    }
}

@Composable
private fun Strength(password: String) {
    val score by produceState<Int?>(null, password) {
        value = if (password.passwordLength() < MIN_PASSWORD) null else withContext(Dispatchers.Default) { passwordStrength(password).toInt() }
    }
    val (text, color) = when (score) {
        null -> R.string.reason_at_least_8 to Palette.muted
        4 -> R.string.strength_strong to Palette.success
        3 -> R.string.strength_good to Palette.success
        2 -> R.string.strength_fair to Palette.warning
        else -> R.string.strength_weak to Palette.danger
    }
    Text(stringResource(text), style = MaterialTheme.typography.bodyMedium, color = color, modifier = Modifier.padding(top = 6.dp).testTag("strength"))
}

@Composable
private fun RestoreScreen(onBack: () -> Unit, onRestored: suspend () -> Unit) {
    val context = LocalContext.current
    val vault = TesseraApplication.of(context).vault
    val scope = rememberCoroutineScope()
    val draft = StartDraft
    var chosen by rememberSaveable { mutableStateOf<Uri?>(null) }
    var backup by remember { mutableStateOf<PickedFile?>(null) }
    var made by remember { mutableStateOf<Long?>(null) }
    var tried by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var fileProblem by remember { mutableStateOf<String?>(null) }
    var passwordProblem by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val passwordFocus = remember { FocusRequester() }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { if (it != null) chosen = it }

    fun explain(failure: Throwable) {
        when (failure) {
            is TesseraException.WrongPassword -> passwordProblem = context.getString(R.string.restore_wrong_password)
            is TesseraException.Corrupt -> fileProblem = context.getString(R.string.restore_damaged)
            is TesseraException.Invalid -> fileProblem = describe(context, failure)
            else -> error = describe(context, failure)
        }
    }

    fun open(uri: Uri) = scope.launch(Dispatchers.Main.immediate) {
        tried = false
        backup = null
        made = null
        fileProblem = null
        passwordProblem = null
        error = null
        val picked = runCatching { readPickedFile(context, uri) }.getOrElse {
            fileProblem = context.getString(R.string.backup_unreadable)
            return@launch
        }
        backup = picked
        runCatching { vault.backupCreated(picked.data) }
            .onSuccess {
                made = it
                passwordFocus.requestFocus()
            }
            .onFailure { explain(it) }
    }

    LaunchedEffect(chosen) { chosen?.let { open(it) } }

    fun restore() {
        if (busy) return
        tried = true
        val picked = backup
        if (picked == null || fileProblem != null) return
        if (draft.backupPassword.isEmpty()) {
            passwordFocus.requestFocus()
            return
        }
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { vault.restoreVault(picked.data, draft.backupPassword, phoneName()) }
                .onSuccess {
                    draft.clear()
                    onRestored()
                }
                .onFailure {
                    explain(it)
                    busy = false
                    if (passwordProblem != null) passwordFocus.requestFocus()
                }
        }
    }

    val leave = { if (!busy) onBack() }
    BackHandler(onBack = leave)

    PairingPage(stringResource(R.string.start_restore), centered = false, leave) {
        Text(stringResource(R.string.restore_subtitle), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            OutlinedButton(backup?.name ?: stringResource(R.string.restore_choose), onClick = { pick.launch(arrayOf("*/*")) }, modifier = Modifier.fillMaxWidth(), enabled = !busy, tag = "restoreChoose")
            val issue = fileProblem ?: stringResource(R.string.restore_choose_first).takeIf { tried && chosen == null }
            val date = made?.let { DateUtils.formatDateTime(context, it, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR) }
            if (issue != null) Text(issue, style = MaterialTheme.typography.bodyMedium, color = Palette.warning, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("restoreFileProblem"))
            else if (date != null) Text(stringResource(R.string.restore_made, date), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("restoreMade"))
        }
        TesseraTextField(
            value = draft.backupPassword,
            onValueChange = {
                draft.backupPassword = it
                passwordProblem = null
            },
            label = stringResource(R.string.restore_password),
            secret = true,
            imeAction = ImeAction.Done,
            onDone = { restore() },
            tag = "restorePassword",
            focusRequester = passwordFocus,
            problem = passwordProblem ?: stringResource(R.string.import_password_needed).takeIf { tried && backup != null && draft.backupPassword.isEmpty() },
            insist = true,
        )
        error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("restoreError")) }
        PrimaryButton(text = stringResource(R.string.restore_button), onClick = { restore() }, busy = busy, tag = "restore")
    }
}

private const val MIN_PASSWORD = 8

private fun phoneName(): String = Build.MODEL?.trim()?.ifEmpty { null } ?: "Phone"

internal suspend fun enterNewVault(activity: FragmentActivity) {
    val app = TesseraApplication.of(activity)
    keepFingerprint(activity, app.settings.values.first())
    app.vault.enter()
}

internal suspend fun keepFingerprint(activity: FragmentActivity, settings: AppSettings?, renew: Boolean = false) {
    val app = TesseraApplication.of(activity)
    val biometric = app.biometric
    if (settings?.biometric != true || !biometric.available || biometric.enrolled && !renew) return
    val _ = runCatching {
        val outcome = biometric.authenticate(activity, biometric.encrypter(), activity.getString(R.string.unlock_keep_biometric))
        if (outcome is Biometric.Outcome.Passed) biometric.store(outcome.cipher, app.vault.keySecret())
    }
}

@Composable
fun UnlockScreen(activity: FragmentActivity) {
    val vault = TesseraApplication.of(activity).vault
    val scope = rememberCoroutineScope()
    val host by vault.joinedThrough.collectAsStateWithLifecycle()
    val through = host
    UnlockPanel(
        activity,
        if (through == null) stringResource(R.string.unlock_subtitle) else stringResource(R.string.join_through, through),
        onStartOver = if (through == null) null else ({ scope.launch(Dispatchers.Main.immediate) { val _ = runCatching { vault.joinLeave() } } }),
    ) { vault.enter() }
}

internal suspend fun confirmOnce(activity: FragmentActivity, password: String) {
    val app = TesseraApplication.of(activity)
    app.vault.confirmPassword(password)
    keepFingerprint(activity, app.settings.values.first(), renew = true)
}

@Composable
internal fun passwordOnceText(activity: FragmentActivity): String {
    val app = TesseraApplication.of(activity)
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    return stringResource(if (settings.biometric && app.biometric.available) R.string.password_once_text else R.string.password_once_plain)
}

@Composable
internal fun PasswordOnce(activity: FragmentActivity, onConfirmed: () -> Unit) {
    val scope = rememberCoroutineScope()
    val throttle = rememberThrottle()
    val shake = rememberShake()
    val view = LocalView.current
    val focus = remember { FocusRequester() }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun confirm() {
        if (throttle.active || busy) return
        if (password.isEmpty()) {
            error = activity.getString(R.string.reason_master_password)
            focus.requestFocus()
            return
        }
        busy = true
        error = null
        scope.launch(Dispatchers.Main.immediate) {
            runCatching { confirmOnce(activity, password) }.onSuccess { onConfirmed() }.onFailure {
                if (!throttle.adopt(it)) error = describe(activity, it)
                shake.play(view)
            }
            busy = false
        }
    }

    LaunchedEffect(Unit) { focus.requestFocus() }
    Text(passwordOnceText(activity), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("passwordOnce"))
    TesseraTextField(
        value = password,
        onValueChange = {
            password = it
            error = null
        },
        label = stringResource(R.string.backup_master_password),
        modifier = Modifier.shaking(shake),
        secret = true,
        imeAction = if (throttle.active) ImeAction.None else ImeAction.Done,
        onDone = { confirm() },
        tag = "oncePassword",
        focusRequester = focus,
        problem = if (throttle.active) stringResource(R.string.error_throttled, throttle.seconds) else error,
        insist = true,
    )
    PrimaryButton(text = stringResource(R.string.setup_continue), onClick = { confirm() }, enabled = !throttle.active, busy = busy, tag = "onceConfirm")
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
fun UnlockPanel(activity: FragmentActivity, subtitle: String, onStartOver: (() -> Unit)? = null, onUnlocked: () -> Unit) {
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
                if (it is TesseraException.Rekeyed) biometric.disable()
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
        if (onStartOver != null) QuietButton(stringResource(R.string.join_not_yours), onClick = onStartOver, modifier = Modifier.align(Alignment.CenterHorizontally), tag = "joinStartOver")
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
