package dev.panzer.tessera.ui.screens

import android.Manifest
import android.annotation.SuppressLint
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.LockPerson
import androidx.compose.material.icons.rounded.MarkEmailUnread
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.PriorityHigh
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Sms
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.BrowserAutofill
import dev.panzer.tessera.ui.components.BrowserHint
import dev.panzer.tessera.ui.components.BrowserStateRow
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.StatusMark
import dev.panzer.tessera.ui.components.rememberBrowserStatuses
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

private enum class Status { Allowed, Missing, Blocked }

@SuppressLint("InlinedApi")
@Composable
fun PermissionsScreen(activity: FragmentActivity, onBack: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val scope = rememberCoroutineScope()
    val grants = rememberGrants(activity)
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val browsers = rememberBrowserStatuses(activity, grants.service)
    val browserHint = BrowserAutofill.attention(activity, browsers)
    val network = rememberPermissionRequest(activity, Manifest.permission.ACCESS_LOCAL_NETWORK) {}
    val camera = rememberPermissionRequest(activity, Manifest.permission.CAMERA) {}
    val sms = rememberPermissionRequest(activity, Manifest.permission.RECEIVE_SMS) {
        scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) }
    }
    val notifications = rememberPermissionRequest(activity, Manifest.permission.POST_NOTIFICATIONS) {
        scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) }
    }
    fun status(granted: Boolean, request: PermissionRequest) = when {
        granted -> Status.Allowed
        request.blocked -> Status.Blocked
        else -> Status.Missing
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = 32.dp)) {
        Header(stringResource(R.string.settings_permissions_section), onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Summary(grants.notAllowed)
            Column {
                SectionLabel(stringResource(R.string.permissions_needed))
                Panel {
                    Column {
                        Permission(
                            icon = Icons.Rounded.Key,
                            title = stringResource(if (grants.unified) R.string.setup_service_title else R.string.setup_autofill_title),
                            purpose = stringResource(
                                when {
                                    grants.unified && !grants.service -> R.string.service_hint
                                    grants.unified -> R.string.setup_service_text
                                    else -> R.string.setup_autofill_text
                                },
                            ),
                            status = if (grants.service) Status.Allowed else Status.Missing,
                            action = stringResource(R.string.reminder_turn_on),
                            onClick = grants::chooseService,
                            tag = "autofill",
                        )
                        if (grants.service && browserHint != null && settings.browserHintDismissed) {
                            Divider()
                            val target = BrowserAutofill.settingsIntent(activity, browserHint)
                            BrowserStateRow(browserHint, onClick = target?.let { intent -> { app.expectingReturn = true; activity.startActivity(intent) } })
                        }
                        if (grants.separatePasskeys) {
                            Divider()
                            Permission(
                                icon = Icons.Rounded.LockPerson,
                                title = stringResource(R.string.setup_passkeys_title),
                                purpose = stringResource(R.string.settings_passkeys_unknown_subtitle),
                                status = null,
                                action = stringResource(R.string.setup_choose),
                                onClick = grants::choosePasskeys,
                                tag = "passkeys",
                            )
                        }
                        if (grants.networkAsked) {
                            Divider()
                            val state = status(grants.network, network)
                            Permission(
                                icon = Icons.Rounded.Wifi,
                                title = stringResource(R.string.setup_network_title),
                                purpose = stringResource(R.string.setup_network_text),
                                status = state,
                                action = stringResource(R.string.setup_allow),
                                onClick = if (state == Status.Missing) network::launch else grants::appInfo,
                                tag = "permission:network",
                            )
                        }
                    }
                }
            }
            if (grants.service && browserHint != null && !settings.browserHintDismissed) {
                BrowserHint(browserHint, onDismiss = { scope.launch(Dispatchers.Main.immediate) { app.settings.setBrowserHintDismissed(true) } })
            }
            Column {
                SectionLabel(stringResource(R.string.permissions_optional))
                Panel {
                    Column {
                        val cameraState = status(grants.camera, camera)
                        Permission(
                            icon = Icons.Rounded.QrCodeScanner,
                            title = stringResource(R.string.setup_camera_title),
                            purpose = stringResource(R.string.setup_camera_text),
                            status = cameraState,
                            action = stringResource(R.string.setup_allow),
                            onClick = if (cameraState == Status.Missing) camera::launch else grants::appInfo,
                            tag = "permission:camera",
                        )
                        if (grants.codesFromNotifications) {
                            Divider()
                            val codesState = if (grants.listener) Status.Allowed else Status.Missing
                            Permission(
                                icon = Icons.Rounded.MarkEmailUnread,
                                title = stringResource(R.string.setup_codes_title),
                                purpose = stringResource(R.string.setup_codes_text),
                                status = codesState,
                                action = stringResource(R.string.setup_allow),
                                onClick = grants::listenerSettings,
                                tag = "permission:codes",
                            )
                        }
                        if (grants.smsCodes) {
                            Divider()
                            val smsState = status(grants.sms, sms)
                            Permission(
                                icon = Icons.Rounded.Sms,
                                title = stringResource(R.string.setup_sms_title),
                                purpose = stringResource(R.string.setup_sms_text),
                                status = smsState,
                                action = stringResource(R.string.setup_allow),
                                onClick = if (smsState == Status.Missing) sms::launch else grants::appInfo,
                                tag = "permission:sms",
                            )
                            Divider()
                            val notificationState = status(grants.notifications, notifications)
                            Permission(
                                icon = Icons.Rounded.Notifications,
                                title = stringResource(R.string.setup_notifications_title),
                                purpose = stringResource(R.string.setup_notifications_text),
                                status = notificationState,
                                action = stringResource(R.string.setup_allow),
                                onClick = if (notificationState == Status.Missing) notifications::launch else grants::notificationSettings,
                                tag = "permission:notifications",
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Summary(missing: Int) {
    val fine = missing == 0
    Panel(Modifier.testTag("permissionsSummary")) {
        Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            StatusMark(if (fine) Icons.Rounded.Check else Icons.Rounded.PriorityHigh, if (fine) Palette.success else Palette.warning)
            Spacer(Modifier.width(14.dp))
            Column {
                Text(
                    if (fine) stringResource(R.string.permissions_all_allowed) else pluralStringResource(R.plurals.permissions_missing, missing, missing),
                    style = MaterialTheme.typography.titleMedium,
                    color = Palette.text,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    stringResource(if (fine) R.string.permissions_ok_hint else R.string.permissions_missing_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.muted,
                )
            }
        }
    }
}

@Composable
private fun Permission(
    icon: ImageVector,
    title: String,
    purpose: String,
    status: Status?,
    action: String,
    onClick: () -> Unit,
    tag: String,
) {
    val allowed = status == Status.Allowed
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(start = 16.dp, end = 8.dp, top = 14.dp, bottom = 14.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StatusMark(
            if (allowed) Icons.Rounded.Check else icon,
            when (status) {
                Status.Allowed -> Palette.success
                null -> Palette.muted
                else -> Palette.warning
            },
        )
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f).padding(end = 8.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text)
            Spacer(Modifier.height(2.dp))
            Text(purpose, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            if (status != null) {
                Spacer(Modifier.height(4.dp))
                Text(
                    stringResource(
                        when (status) {
                            Status.Allowed -> R.string.permission_allowed
                            Status.Missing -> R.string.permission_not_allowed
                            Status.Blocked -> R.string.setup_blocked_help
                        },
                    ),
                    style = MaterialTheme.typography.labelLarge,
                    color = if (allowed) Palette.success else Palette.warning,
                    modifier = Modifier.testTag("$tag:${status.name.lowercase()}"),
                )
            }
        }
        if (allowed) {
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = Palette.faint, modifier = Modifier.padding(end = 8.dp))
        } else {
            QuietButton(if (status == Status.Blocked) stringResource(R.string.setup_app_info) else action, onClick = onClick, tag = "$tag:action")
        }
    }
}
