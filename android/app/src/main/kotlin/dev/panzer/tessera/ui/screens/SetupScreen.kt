package dev.panzer.tessera.ui.screens

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.view.autofill.AutofillManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Sms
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.BuildConfig
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.SmsReceiver
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

class Grants(private val activity: FragmentActivity) {
    val autofill: Boolean = activity.getSystemService(AutofillManager::class.java).hasEnabledAutofillServices()
    val sms: Boolean = SmsReceiver.allowed(activity)
    val notifications: Boolean = CodeNotifications.allowed(activity)
    val smsCodes: Boolean = BuildConfig.SMS && activity.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY_MESSAGING)

    fun chooseAutofill() {
        TesseraApplication.of(activity).expectingReturn = true
        activity.startActivity(Intent(Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, Uri.parse("package:${activity.packageName}")))
    }

    fun appInfo() {
        TesseraApplication.of(activity).expectingReturn = true
        activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}")))
    }
}

@Composable
fun rememberGrants(activity: FragmentActivity): Grants {
    var revision by remember { mutableIntStateOf(0) }
    val lifecycle = LocalLifecycleOwner.current
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) revision++ }
        lifecycle.lifecycle.addObserver(observer)
        onDispose { lifecycle.lifecycle.removeObserver(observer) }
    }
    return remember(revision) { Grants(activity) }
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

const val BLOCKED_HELP = "Android no longer asks for this. Open App info → Permissions and allow it there. " +
    "If it is greyed out, first tap ⋮ in App info → Allow restricted settings."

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
    val finish: () -> Unit = {
        scope.launch(Dispatchers.Main.immediate) {
            app.settings.setSetupSeen(SETUP_VERSION)
            onDone()
        }
    }
    BackHandler(onBack = finish)
    val smsOn = grants.sms && settings.smsCodes
    val notificationsOn = grants.notifications && settings.smsNotification
    val everything = grants.autofill && (!grants.smsCodes || smsOn && notificationsOn)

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
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", finish, tag = "setupBack")
            Text("Set up Tessera", style = MaterialTheme.typography.headlineMedium, color = Palette.text)
        }
        Text(
            "A few switches let Tessera fill things in for you. You can change any of them later in Settings.",
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
        )
        Spacer(Modifier.height(4.dp))
        SetupItem(
            icon = Icons.Rounded.Key,
            title = "Autofill",
            text = "Fills logins and one-time codes in apps and in the browser.",
            done = grants.autofill,
            action = "Choose",
            onAction = grants::chooseAutofill,
            tag = "setupAutofill",
        )
        if (grants.smsCodes) {
            SetupItem(
                icon = Icons.Rounded.Sms,
                title = "Codes from SMS",
                text = "Offers a verification code above the keyboard as soon as it arrives, and on your computer when you are at home. " +
                    "Codes stay in memory for 5 minutes and are never saved.",
                done = smsOn,
                action = if (grants.sms) "Turn on" else "Allow",
                onAction = {
                    if (grants.sms) scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) } else sms.launch()
                },
                blocked = sms.blocked && !grants.sms,
                onAppInfo = grants::appInfo,
                tag = "setupSms",
            )
            SetupItem(
                icon = Icons.Rounded.Notifications,
                title = "Notifications",
                text = "Shows a quiet notification to copy the code, for apps whose code field autofill cannot reach.",
                done = notificationsOn,
                action = if (grants.notifications) "Turn on" else "Allow",
                onAction = {
                    if (grants.notifications) scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) } else notifications.launch()
                },
                blocked = notifications.blocked && !grants.notifications,
                onAppInfo = grants::appInfo,
                tag = "setupNotifications",
            )
        }
        Spacer(Modifier.height(8.dp))
        PrimaryButton(text = if (everything) "Done" else "Continue", onClick = finish, tag = "setupDone")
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
    blocked: Boolean = false,
    onAppInfo: () -> Unit = {},
) {
    Panel(Modifier.testTag(tag)) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 16.dp, bottom = if (done) 16.dp else 8.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Box(
                    Modifier.size(38.dp).clip(CircleShape).background(if (done) Palette.accent else Palette.raised),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(if (done) Icons.Rounded.Check else icon, contentDescription = null, tint = if (done) Palette.text else Palette.muted, modifier = Modifier.size(20.dp))
                }
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text)
                    Spacer(Modifier.height(2.dp))
                    Text(text, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                    if (blocked) {
                        Spacer(Modifier.height(8.dp))
                        Text(BLOCKED_HELP, style = MaterialTheme.typography.bodyMedium, color = Palette.warning)
                    }
                }
            }
            if (!done) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    if (blocked) QuietButton("App info", onClick = onAppInfo, tag = "${tag}AppInfo")
                    QuietButton(action, onClick = onAction, tag = "${tag}Action")
                }
            }
        }
    }
}
