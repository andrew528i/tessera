package dev.panzer.tessera.ui.screens

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import android.view.autofill.AutofillManager
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.LockPerson
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Sms
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.BuildConfig
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.BrowserAutofill
import dev.panzer.tessera.data.CodeListener
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.PasswordService
import dev.panzer.tessera.data.Permissions
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.SampleActivity
import dev.panzer.tessera.ui.components.BrowserHint
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.StatusMark
import dev.panzer.tessera.ui.components.rememberBrowserStatuses
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@SuppressLint("InlinedApi")
class Grants(private val context: Context) {
    val autofill: Boolean = context.getSystemService(AutofillManager::class.java).hasEnabledAutofillServices()
    val sms: Boolean = SmsReceiver.allowed(context)
    val notifications: Boolean = CodeNotifications.allowed(context)
    val smsCodes: Boolean = BuildConfig.SMS && context.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY_MESSAGING)
    val codesFromNotifications: Boolean = BuildConfig.NOTIFICATION_CODES
    val listener: Boolean = codesFromNotifications && CodeListener.allowed(context)
    val camera: Boolean = Permissions.missing(context, Manifest.permission.CAMERA).isEmpty()
    val networkAsked: Boolean = Permissions.known(context, Manifest.permission.ACCESS_LOCAL_NETWORK)
    val network: Boolean = Permissions.missing(context, Manifest.permission.ACCESS_LOCAL_NETWORK).isEmpty()
    val unified: Boolean = PasswordService.unified
    val separatePasskeys: Boolean = Build.VERSION.SDK_INT == Build.VERSION_CODES.UPSIDE_DOWN_CAKE
    val service: Boolean = autofill && PasswordService.passkeysOn(context) != false
    val missing: Set<String> = buildSet {
        if (!service) add(Prompts.SERVICE)
        if (networkAsked && !network) add(Prompts.NETWORK)
        if (smsCodes && !sms) add(Prompts.SMS)
        if (smsCodes && !notifications) add(Prompts.NOTIFICATIONS)
    }
    val notAllowed: Int = missing.size + (if (codesFromNotifications && !listener) 1 else 0) + if (camera) 0 else 1

    fun chooseService() {
        TesseraApplication.of(context).expectingReturn = true
        PasswordService.choose(context)
    }

    fun choosePasskeys() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return
        TesseraApplication.of(context).expectingReturn = true
        androidx.credentials.CredentialManager.create(context).createSettingsPendingIntent().send()
    }

    fun notificationSettings() {
        TesseraApplication.of(context).expectingReturn = true
        context.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
    }

    fun listenerSettings() {
        TesseraApplication.of(context).expectingReturn = true
        val detail = Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
            .putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, ComponentName(context.packageName, CodeListener::class.java.name).flattenToString())
        if (runCatching { context.startActivity(detail) }.isFailure) {
            context.startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
        }
    }

    fun appInfo() {
        TesseraApplication.of(context).expectingReturn = true
        context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri()))
    }
}

@Composable
fun rememberGrants(context: Context): Grants {
    var revision by remember { mutableIntStateOf(0) }
    val lifecycle = LocalLifecycleOwner.current
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) revision++ }
        lifecycle.lifecycle.addObserver(observer)
        onDispose { lifecycle.lifecycle.removeObserver(observer) }
    }
    return remember(revision) { Grants(context) }
}

class PermissionRequest(val blocked: Boolean, private val start: () -> Unit) {
    fun launch() = start()
}

@Composable
fun rememberPermissionRequest(activity: FragmentActivity, permission: String, onGranted: () -> Unit): PermissionRequest {
    var blocked by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        blocked = !granted && !activity.shouldShowRequestPermissionRationale(permission)
        if (granted) onGranted()
    }
    return PermissionRequest(blocked) { launcher.launch(permission) }
}

@SuppressLint("InlinedApi")
@Composable
fun SetupScreen(activity: FragmentActivity, onDone: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val grants = rememberGrants(activity)
    val scope = rememberCoroutineScope()
    val sms = rememberPermissionRequest(activity, Manifest.permission.RECEIVE_SMS) {
        scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) }
    }
    val notifications = rememberPermissionRequest(activity, Manifest.permission.POST_NOTIFICATIONS) {
        scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) }
    }
    val camera = rememberPermissionRequest(activity, Manifest.permission.CAMERA) {}
    var tried by rememberSaveable { mutableStateOf(false) }
    val sample = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) tried = true
    }
    val network = rememberPermissionRequest(activity, Manifest.permission.ACCESS_LOCAL_NETWORK) {}
    val finish: () -> Unit = {
        scope.launch(Dispatchers.Main.immediate) {
            app.settings.decline(grants.missing)
            app.settings.setSetupSeen(SETUP_VERSION)
            onDone()
        }
    }
    BackHandler(onBack = finish)
    val smsOn = grants.sms && settings.smsCodes
    val notificationsOn = grants.notifications && settings.smsNotification
    val everything = grants.service && (!grants.networkAsked || grants.network) && (!grants.smsCodes || smsOn && notificationsOn)
    val browsers = rememberBrowserStatuses(activity, grants.service)
    val browserHint = BrowserAutofill.attention(activity, browsers)

    Column(
        Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 24.dp)
            .testTag("setup"),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.setup_back), finish, tag = "setupBack")
            Text(stringResource(R.string.setup_title), style = MaterialTheme.typography.headlineMedium, color = Palette.text)
        }
        Text(
            stringResource(R.string.setup_intro),
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
        )
        Spacer(Modifier.height(4.dp))
        SetupItem(
            icon = Icons.Rounded.Key,
            title = stringResource(if (grants.unified) R.string.setup_service_title else R.string.setup_autofill_title),
            text = stringResource(if (grants.unified) R.string.setup_service_text else R.string.setup_autofill_text),
            hint = stringResource(R.string.service_hint).takeIf { grants.unified },
            done = grants.service,
            action = stringResource(R.string.setup_choose),
            onAction = grants::chooseService,
            tag = "setupAutofill",
        )
        if (grants.service && browserHint != null && !settings.browserHintDismissed) {
            BrowserHint(browserHint, onDismiss = { scope.launch(Dispatchers.Main.immediate) { app.settings.setBrowserHintDismissed(true) } })
        }
        if (grants.service) {
            SetupItem(
                icon = Icons.Rounded.TouchApp,
                title = stringResource(R.string.setup_try_title),
                text = stringResource(R.string.setup_try_text),
                done = tried,
                action = stringResource(R.string.setup_try_action),
                onAction = { sample.launch(Intent(activity, SampleActivity::class.java)) },
                tag = "setupTry",
            )
        }
        if (app.biometric.available && !app.vault.isHidden()) {
            SetupItem(
                icon = Icons.Rounded.Fingerprint,
                title = stringResource(R.string.settings_biometric),
                text = stringResource(R.string.setup_biometric_text),
                done = settings.biometric && app.biometric.enrolled,
                action = stringResource(R.string.setup_turn_on),
                onAction = {
                    scope.launch(Dispatchers.Main.immediate) {
                        runCatching {
                            val outcome = app.biometric.authenticate(activity, app.biometric.encrypter(), activity.getString(R.string.settings_biometric_turn_on))
                            if (outcome !is Biometric.Outcome.Passed) return@launch
                            app.biometric.store(outcome.cipher, app.vault.keySecret())
                            app.settings.setBiometric(true)
                        }.onFailure { Toast.makeText(activity, describe(activity, it), Toast.LENGTH_SHORT).show() }
                    }
                },
                tag = "setupBiometric",
            )
        }
        if (grants.separatePasskeys) {
            SetupItem(
                icon = Icons.Rounded.LockPerson,
                title = stringResource(R.string.setup_passkeys_title),
                text = stringResource(R.string.setup_passkeys_text),
                done = false,
                action = stringResource(R.string.setup_choose),
                onAction = grants::choosePasskeys,
                tag = "setupPasskeys",
            )
        }
        if (grants.networkAsked) {
            SetupItem(
                icon = Icons.Rounded.Wifi,
                title = stringResource(R.string.setup_network_title),
                text = stringResource(R.string.setup_network_text),
                done = grants.network,
                action = stringResource(R.string.setup_allow),
                onAction = network::launch,
                blocked = network.blocked && !grants.network,
                onAppInfo = grants::appInfo,
                tag = "setupNetwork",
            )
        }
        SetupItem(
            icon = Icons.Rounded.QrCodeScanner,
            title = stringResource(R.string.setup_camera_title),
            text = stringResource(R.string.setup_camera_text),
            done = grants.camera,
            action = stringResource(R.string.setup_allow),
            onAction = camera::launch,
            blocked = camera.blocked && !grants.camera,
            onAppInfo = grants::appInfo,
            tag = "setupCamera",
        )
        if (grants.smsCodes) {
            SetupItem(
                icon = Icons.Rounded.Sms,
                title = stringResource(R.string.setup_sms_title),
                text = stringResource(R.string.setup_sms_text),
                done = smsOn,
                action = stringResource(if (grants.sms) R.string.setup_turn_on else R.string.setup_allow),
                onAction = {
                    if (grants.sms) scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) } else sms.launch()
                },
                blocked = sms.blocked && !grants.sms,
                onAppInfo = grants::appInfo,
                tag = "setupSms",
            )
            SetupItem(
                icon = Icons.Rounded.Notifications,
                title = stringResource(R.string.setup_notifications_title),
                text = stringResource(R.string.setup_notifications_text),
                done = notificationsOn,
                action = stringResource(if (grants.notifications) R.string.setup_turn_on else R.string.setup_allow),
                onAction = {
                    if (grants.notifications) scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) } else notifications.launch()
                },
                blocked = notifications.blocked && !grants.notifications,
                onAppInfo = grants::appInfo,
                tag = "setupNotifications",
            )
        }
        Spacer(Modifier.height(8.dp))
        PrimaryButton(text = stringResource(if (everything) R.string.setup_done else R.string.setup_continue), onClick = finish, tag = "setupDone")
    }
}

@Composable
private fun SetupItem(
    icon: ImageVector,
    title: String,
    text: String,
    done: Boolean,
    action: String,
    onAction: () -> Unit,
    tag: String,
    hint: String? = null,
    blocked: Boolean = false,
    onAppInfo: () -> Unit = {},
) {
    Panel(Modifier.testTag(tag)) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 16.dp, bottom = if (done) 16.dp else 8.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                StatusMark(if (done) Icons.Rounded.Check else icon, if (done) Palette.success else Palette.muted)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text)
                    Spacer(Modifier.height(2.dp))
                    Text(text, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                    if (hint != null && !done) {
                        Spacer(Modifier.height(8.dp))
                        Text(hint, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                    }
                    if (blocked) {
                        Spacer(Modifier.height(8.dp))
                        Text(stringResource(R.string.setup_blocked_help), style = MaterialTheme.typography.bodyMedium, color = Palette.warning)
                    }
                }
            }
            if (!done) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    if (blocked) QuietButton(stringResource(R.string.setup_app_info), onClick = onAppInfo, tag = "${tag}AppInfo")
                    QuietButton(action, onClick = onAction, tag = "${tag}Action")
                }
            }
        }
    }
}
