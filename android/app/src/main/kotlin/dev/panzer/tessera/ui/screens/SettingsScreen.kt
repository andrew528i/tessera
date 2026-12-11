package dev.panzer.tessera.ui.screens

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.text.format.DateUtils
import android.view.autofill.AutofillManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AUTO_LOCK_CHOICES
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.Divider
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.Panel
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.SettingRow
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo

@Composable
private fun Header(title: String, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconAction(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onBack, tag = "back")
        Text(title, style = MaterialTheme.typography.titleLarge, color = Palette.text)
    }
}

@Composable
private fun Toggle(checked: Boolean, onChange: (Boolean) -> Unit, tag: String) {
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
    onSetup: () -> Unit,
    onGenerated: () -> Unit,
    onMessage: (String) -> Unit,
) {
    val app = TesseraApplication.of(activity)
    val vault = app.vault
    val biometric = app.biometric
    val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
    val sync by vault.sync.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var changing by remember { mutableStateOf(false) }

    Column(
        Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(bottom = 32.dp),
    ) {
        Header("Settings", onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Column {
                SectionLabel("Sync")
                Panel {
                    Column {
                        SettingRow(
                            title = "Sync now",
                            subtitle = when {
                                sync.running -> "Syncing…"
                                sync.error != null -> sync.error
                                sync.last > 0 -> "Last synced " + DateUtils.getRelativeTimeSpanString(sync.last, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS)
                                else -> "Syncs with panzer on the home network"
                            },
                            onClick = {
                                scope.launch(Dispatchers.Main.immediate) {
                                    runCatching { vault.syncNow() }
                                        .onSuccess { onMessage("Synced: ${it.received} received, ${it.sent} sent") }
                                        .onFailure { onMessage(describe(it)) }
                                }
                            },
                            tag = "syncNow",
                        )
                        Divider()
                        SettingRow(
                            title = "Background sync",
                            subtitle = "Downloads encrypted changes at home, even while Tessera is locked",
                            onClick = null,
                            trailing = {
                                Toggle(settings.backgroundSync, { scope.launch(Dispatchers.Main.immediate) { app.settings.setBackgroundSync(it) } }, tag = "backgroundSyncToggle")
                            },
                        )
                    }
                }
            }
            Column {
                SectionLabel("Autofill")
                Panel {
                    Column {
                        val autofill = activity.getSystemService(AutofillManager::class.java)
                        var enabled by remember { mutableStateOf(autofill.hasEnabledAutofillServices()) }
                        val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current
                        androidx.compose.runtime.DisposableEffect(lifecycle) {
                            val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
                                if (event == androidx.lifecycle.Lifecycle.Event.ON_RESUME) enabled = autofill.hasEnabledAutofillServices()
                            }
                            lifecycle.lifecycle.addObserver(observer)
                            onDispose { lifecycle.lifecycle.removeObserver(observer) }
                        }
                        SettingRow(
                            title = if (enabled) "Tessera fills passwords" else "Use Tessera for autofill",
                            subtitle = if (enabled) "In apps and in the browser. In Vanadium also turn on Settings → Autofill services → Autofill using another service."
                            else "Tap to choose Tessera as the autofill service",
                            onClick = {
                                activity.startActivity(
                                    Intent(Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, Uri.parse("package:${activity.packageName}")),
                                )
                            },
                            tag = "autofill",
                        )
                        Divider()
                        SettingRow("Permissions and setup", "Everything Tessera may use on this phone, in one place", onClick = onSetup, tag = "openSetup")
                    }
                }
            }
            val grants = rememberGrants(activity)
            if (grants.telephony) {
                val sms = rememberPermissionRequest(activity, Manifest.permission.RECEIVE_SMS) {
                    scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(true) }
                }
                val notifications = rememberPermissionRequest(activity, Manifest.permission.POST_NOTIFICATIONS) {
                    scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(true) }
                }
                Column {
                    SectionLabel("Codes from SMS")
                    Panel {
                        Column {
                            SettingRow(
                                title = "Suggest codes from SMS",
                                subtitle = when {
                                    sms.blocked && !grants.sms -> BLOCKED_HELP
                                    else -> "Above the keyboard for 5 minutes after the message arrives, also while Tessera is locked"
                                },
                                onClick = if (sms.blocked && !grants.sms) grants::appInfo else null,
                                trailing = {
                                    Toggle(settings.smsCodes && grants.sms, { enabled ->
                                        when {
                                            enabled && !grants.sms -> sms.launch()
                                            else -> scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsCodes(enabled) }
                                        }
                                    }, tag = "smsToggle")
                                },
                            )
                            Divider()
                            SettingRow(
                                title = "Copy from a notification",
                                subtitle = when {
                                    notifications.blocked && !grants.notifications -> BLOCKED_HELP
                                    else -> "For apps whose code field autofill cannot reach. The code itself is not shown."
                                },
                                onClick = if (notifications.blocked && !grants.notifications) grants::appInfo else null,
                                trailing = {
                                    Toggle(settings.smsNotification && grants.notifications, { enabled ->
                                        when {
                                            enabled && !grants.notifications -> notifications.launch()
                                            else -> scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsNotification(enabled) }
                                        }
                                    }, tag = "smsNotificationToggle")
                                },
                            )
                            Divider()
                            SettingRow(
                                title = "Send to the computer at home",
                                subtitle = "Over the same encrypted link as sync. The hub forgets codes after 5 minutes.",
                                onClick = null,
                                trailing = {
                                    Toggle(settings.smsRelay, { scope.launch(Dispatchers.Main.immediate) { app.settings.setSmsRelay(it) } }, tag = "smsRelayToggle")
                                },
                            )
                        }
                    }
                }
            }
            Column {
                SectionLabel("Security")
                Panel {
                    Column {
                        SettingRow(
                            title = "Unlock with fingerprint",
                            subtitle = if (biometric.available) "The key lives in the phone's secure chip" else "No fingerprint is set up on this phone",
                            onClick = null,
                            trailing = {
                                Toggle(settings.biometric && biometric.enrolled, { enabled ->
                                    scope.launch(Dispatchers.Main.immediate) {
                                        if (enabled) {
                                            runCatching {
                                                val outcome = biometric.authenticate(activity, biometric.encrypter(), "Turn on fingerprint unlock")
                                                if (outcome !is Biometric.Outcome.Passed) return@launch
                                                biometric.store(outcome.cipher, vault.keySecret())
                                                app.settings.setBiometric(true)
                                            }.onFailure { onMessage(describe(it)) }
                                        } else {
                                            biometric.disable()
                                            app.settings.setBiometric(false)
                                        }
                                    }
                                }, tag = "biometricToggle")
                            },
                        )
                        Divider()
                        SettingRow(
                            title = "Block screenshots",
                            subtitle = "Hides Tessera in screenshots and recent apps",
                            onClick = null,
                            trailing = { Toggle(settings.secureScreen, { scope.launch(Dispatchers.Main.immediate) { app.settings.setSecureScreen(it) } }, tag = "secureToggle") },
                        )
                        Divider()
                        SettingRow(
                            title = "Auto-lock",
                            subtitle = "${settings.autoLockMinutes} min after leaving Tessera or filling a login, and at once when the screen turns off",
                            onClick = {
                                val next = AUTO_LOCK_CHOICES[(AUTO_LOCK_CHOICES.indexOf(settings.autoLockMinutes) + 1) % AUTO_LOCK_CHOICES.size]
                                scope.launch(Dispatchers.Main.immediate) { app.settings.setAutoLock(next) }
                            },
                            tag = "autoLock",
                        )
                        Divider()
                        SettingRow("Change master password", "Changes it on every device", onClick = { changing = true }, tag = "changePassword")
                        Divider()
                        SettingRow("Lock now", null, onClick = { vault.lock() }, tag = "lockNow")
                    }
                }
            }
            Column {
                SectionLabel("Appearance")
                Panel {
                    SettingRow(
                        title = "Website icons",
                        subtitle = "Downloaded straight from each site, never through a third party, and kept on the phone",
                        onClick = null,
                        trailing = {
                            Toggle(settings.websiteIcons, { enabled ->
                                scope.launch(Dispatchers.Main.immediate) {
                                    app.settings.setWebsiteIcons(enabled)
                                    if (!enabled) WebsiteIcons.clear(activity)
                                }
                            }, tag = "iconsToggle")
                        },
                    )
                }
            }
            Column {
                SectionLabel("Organize")
                Panel {
                    Column {
                        SettingRow("Groups", null, onClick = onGroups, tag = "groups")
                        Divider()
                        SettingRow("Generated passwords", "Passwords made for sign-up forms, ready to save as logins", onClick = onGenerated, tag = "generatedList")
                        Divider()
                        SettingRow("Trash", "Items stay there for 30 days", onClick = onTrash, tag = "trashList")
                    }
                }
            }
        }
    }

    if (changing) ChangePassword(onDone = { message ->
        changing = false
        if (message != null) onMessage(message)
    })
}

@Composable
private fun ChangePassword(onDone: (String?) -> Unit) {
    val app = TesseraApplication.of(androidx.compose.ui.platform.LocalContext.current)
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf("") }
    var new by remember { mutableStateOf("") }
    var repeat by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        onDismissRequest = { if (!busy) onDone(null) },
        containerColor = Palette.surface,
        title = { Text("Change master password") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TesseraTextField(current, { current = it }, "Current password", secret = true, tag = "currentPassword")
                TesseraTextField(new, { new = it }, "New password", secret = true, tag = "newPassword")
                TesseraTextField(repeat, { repeat = it }, "Repeat it", secret = true, imeAction = ImeAction.Done, tag = "repeatPassword")
                Text("You need to be at home: every device switches to the new password.", color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                error?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium) }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && current.isNotEmpty() && new.length >= 8 && new == repeat,
                onClick = {
                    busy = true
                    scope.launch(Dispatchers.Main.immediate) {
                        runCatching { app.vault.changePassword(current, new) }
                            .onSuccess {
                                app.biometric.disable()
                                app.settings.setBiometric(false)
                                onDone("Master password changed. Turn fingerprint unlock on again in Settings.")
                            }
                            .onFailure { error = describe(it) }
                        busy = false
                    }
                },
                modifier = Modifier.testTag("confirmChange"),
            ) { Text(if (busy) "Changing…" else "Change") }
        },
        dismissButton = { TextButton(onClick = { onDone(null) }, enabled = !busy) { Text("Cancel") } },
    )
}

@Composable
fun GroupsScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val vault = TesseraApplication.of(androidx.compose.ui.platform.LocalContext.current).vault
    val groups by vault.groups.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var editing by remember { mutableStateOf<GroupInfo?>(null) }
    var creating by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<GroupInfo?>(null) }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState())) {
        Header("Groups", onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Groups are optional. Items without a group are in General.", color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
            if (groups.isNotEmpty()) {
                Panel {
                    Column {
                        groups.forEachIndexed { index, group ->
                            if (index > 0) Divider()
                            SettingRow(
                                title = group.name,
                                subtitle = "${group.count} item" + if (group.count == 1u) "" else "s",
                                onClick = { editing = group },
                                trailing = { QuietButton("Delete", onClick = { deleting = group }, color = Palette.danger, tag = "deleteGroup:${group.name}") },
                                tag = "groupRow:${group.name}",
                            )
                        }
                    }
                }
            }
            QuietButton("+ New group", onClick = { creating = true }, tag = "newGroup")
        }
    }

    if (creating || editing != null) {
        var name by remember(editing) { mutableStateOf(editing?.name.orEmpty()) }
        AlertDialog(
            onDismissRequest = { creating = false; editing = null },
            containerColor = Palette.surface,
            title = { Text(if (editing == null) "New group" else "Rename group") },
            text = { TesseraTextField(name, { name = it }, "Name", capitalize = true, imeAction = ImeAction.Done, tag = "groupName") },
            confirmButton = {
                TextButton(enabled = name.isNotBlank(), onClick = {
                    val target = editing
                    creating = false
                    editing = null
                    scope.launch(Dispatchers.Main.immediate) {
                        runCatching { if (target == null) vault.createGroup(name.trim()) else vault.renameGroup(target.id, name.trim()) }
                            .onFailure { onMessage(describe(it)) }
                    }
                }, modifier = Modifier.testTag("saveGroup")) { Text("Save") }
            },
            dismissButton = { TextButton(onClick = { creating = false; editing = null }) { Text("Cancel") } },
        )
    }

    deleting?.let { group ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            containerColor = Palette.surface,
            title = { Text("Delete ${group.name}?") },
            text = { Text("Its items stay, without a group.") },
            confirmButton = {
                TextButton(onClick = {
                    deleting = null
                    scope.launch(Dispatchers.Main.immediate) { runCatching { vault.deleteGroup(group.id) }.onFailure { onMessage(describe(it)) } }
                }, modifier = Modifier.testTag("confirmDeleteGroup")) { Text("Delete", color = Palette.danger) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text("Cancel") } },
        )
    }
}

@Composable
fun TrashScreen(onBack: () -> Unit, onMessage: (String) -> Unit) {
    val vault = TesseraApplication.of(androidx.compose.ui.platform.LocalContext.current).vault
    val scope = rememberCoroutineScope()
    var trashed by remember { mutableStateOf<List<Entry>>(emptyList()) }
    var refresh by remember { mutableStateOf(0) }
    LaunchedEffect(refresh) { trashed = runCatching { vault.trashed() }.getOrDefault(emptyList()) }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState())) {
        Header("Trash", onBack)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (trashed.isEmpty()) Text("The trash is empty", color = Palette.muted, modifier = Modifier.testTag("trashEmpty"))
            trashed.forEach { entry ->
                Panel {
                    Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Avatar(entry.title, size = 36.dp, website = entry.urls.firstOrNull())
                        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                            Text(entry.title, color = Palette.text, style = MaterialTheme.typography.titleMedium)
                            entry.trashed?.let {
                                Text("Deleted " + DateUtils.getRelativeTimeSpanString(it.toLong(), System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS), color = Palette.muted, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                        QuietButton("Restore", onClick = {
                            scope.launch(Dispatchers.Main.immediate) {
                                runCatching { vault.restore(entry.id) }.onSuccess { onMessage("Restored ${entry.title}") }.onFailure { onMessage(describe(it)) }
                                refresh++
                            }
                        }, tag = "restore:${entry.title}")
                        QuietButton("Delete", color = Palette.danger, onClick = {
                            scope.launch(Dispatchers.Main.immediate) {
                                runCatching { vault.purge(entry.id) }.onFailure { onMessage(describe(it)) }
                                refresh++
                            }
                        }, tag = "purge:${entry.title}")
                    }
                }
            }
        }
    }
}
