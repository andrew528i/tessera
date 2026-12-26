package dev.panzer.tessera.autofill

import android.app.PendingIntent
import android.app.assist.AssistStructure
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.service.autofill.Dataset
import android.service.autofill.Field
import android.service.autofill.Presentations
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.GeneratedPassword
import dev.panzer.tessera.data.GroupFilter
import dev.panzer.tessera.data.PasswordService
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.SheetActivity
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.components.ALL_GROUPS
import dev.panzer.tessera.ui.components.Avatar
import dev.panzer.tessera.ui.components.EntryChoice
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.Pill
import dev.panzer.tessera.ui.components.SelectionMark
import dev.panzer.tessera.ui.components.SectionLabel
import dev.panzer.tessera.ui.components.GroupPills
import dev.panzer.tessera.ui.components.HoldChoice
import dev.panzer.tessera.ui.components.HoldMenu
import dev.panzer.tessera.ui.components.LocalVeil
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.SecondsLeft
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.Veil
import dev.panzer.tessera.ui.components.groupFilter
import dev.panzer.tessera.ui.rememberSearch
import dev.panzer.tessera.ui.screens.NewGroupDialog
import dev.panzer.tessera.ui.components.rememberGroupFling
import dev.panzer.tessera.ui.components.rememberGroupTabs
import dev.panzer.tessera.ui.screens.RecentPasswordsList
import dev.panzer.tessera.ui.screens.recentTitle
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import androidx.activity.compose.BackHandler
import dev.panzer.tessera.data.AppSettings
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.tessera.Entry
import uniffi.tessera.GroupInfo
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.SaveResult
import uniffi.tessera.SavedLogin
import uniffi.tessera.TesseraException
import uniffi.tessera.maskedValue

class AutofillActivity : SheetActivity() {
    enum class Mode { Pick, Entry, Save, Confirm, Generate, SmsCode, Recent, Card, Passkeys }

    private enum class Part { Username, Password, Code }

    private class Choice(val part: Part, val label: String, val shown: String, val value: String, val expiresAt: Long? = null, val period: Long = 30)

    private class Held(val entry: Entry, val choices: List<Choice>)

    private data class Plan(val ready: Boolean = false, val match: MatchResult? = null, val entries: List<Entry> = emptyList(), val groups: List<GroupInfo> = emptyList(), val related: List<Entry> = emptyList())

    private data class UndoSnapshot(val id: String, val fields: List<FieldValue>, val group: String?)

    private data class Confirmation(val title: String, val username: String?, val result: SaveResult?, val saved: SavedLogin? = null, val record: String? = null, val snapshot: UndoSnapshot? = null, val destination: SaveDestination? = null)

    private lateinit var form: Form
    private lateinit var mode: Mode
    private var confirmation by mutableStateOf<Confirmation?>(null)
    private var adjusting by mutableStateOf(false)
    private var choosing by mutableStateOf(false)

    override val heading: String get() = when (mode) {
        Mode.Confirm, Mode.Save -> form.network?.let { if (it.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, it) } ?: getString(R.string.autofill_save_login, Matcher.title(this, form.target))
        Mode.SmsCode -> getString(R.string.sms_code)
        Mode.Passkeys -> getString(R.string.autofill_passkeys_off)
        else -> getString(R.string.autofill_fill, Matcher.title(this, form.target))
    }

    override suspend fun needsUnlock(): Boolean = when (mode) {
        Mode.Passkeys, Mode.Generate -> false
        Mode.Save, Mode.Confirm -> {
            val vault = TesseraApplication.of(this).vault
            if (vault.isUnlockedFor(form.target)) false
            else form.network != null || !vault.canSaveLocked()
        }
        else -> true
    }

    override fun fillTarget(): Target = form.target

    private var login by mutableStateOf("")
    private var chosenRecent by mutableStateOf<GeneratedPassword?>(null)
    private var loginSource = "none"
    private var changing = false
    private var signup = false
    private var asking by mutableStateOf<Held?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        mode = Mode.valueOf(intent.getStringExtra(MODE) ?: Mode.Pick.name)
        changing = intent.getBooleanExtra(CHANGING, false)
        signup = intent.getBooleanExtra(SIGNUP, false)
        val reset = intent.getBooleanExtra(RESET, false)
        val live = live()
        form = Form(
            usernames = ids(USERNAMES),
            passwords = ids(PASSWORDS),
            codes = ids(CODES),
            target = Target(intent.getStringExtra(DOMAIN), intent.getStringExtra(PACKAGE), intent.getBooleanExtra(VIA_APP, false)),
            username = live?.username ?: intent.getStringExtra(SAVED_USERNAME),
            password = intent.getStringExtra(SAVED_PASSWORD),
            digits = intent.getBooleanExtra(DIGITS, false),
            signup = signup,
            reset = reset,
            current = intent.getStringExtra(SAVED_CURRENT),
            network = intent.getStringExtra(NETWORK),
            focused = live?.focused,
            cards = intent.getParcelableArrayListExtra(CARDS, Bundle::class.java).orEmpty().mapNotNull(CardField::from),
        )
        login = form.username.orEmpty()
        loginSource = if (login.isEmpty()) "none" else "field"
        super.onCreate(savedInstanceState)
    }

    private fun live(): Form? = runCatching {
        intent.getParcelableExtra(AutofillManager.EXTRA_ASSIST_STRUCTURE, AssistStructure::class.java)?.let { Form.parse(it, quiet = true) }
    }.onFailure { Diagnostics.log("autofill", "could not read the form at authentication", it) }.getOrNull()

    private fun deliver(dataset: Dataset, keep: Boolean = false) {
        val result = Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, dataset)
        if (!keep) result.putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT_EPHEMERAL_DATASET, true)
        setResult(RESULT_OK, result)
    }

    private fun ids(key: String): List<AutofillId> = intent.getParcelableArrayListExtra(key, AutofillId::class.java).orEmpty()

    override fun proceed() {
        when (mode) {
            Mode.Entry -> intent.getStringExtra(ENTRY)?.let { id -> fill(id) } ?: finish()
            Mode.Save -> {
                if (login.isEmpty()) {
                    val guess = form.guessLogin(form.target.domain != null && !form.target.viaApp)
                    login = guess.username.orEmpty()
                    loginSource = guess.source
                }
                step = Step.Content
            }
            Mode.Confirm -> autoSave()
            Mode.Pick -> step = Step.Content
            Mode.Generate -> generateForSignup()
            Mode.SmsCode -> waitForCode()
            Mode.Recent -> intent.getStringExtra(ENTRY)?.let { id -> recent(id) } ?: finish()
            Mode.Card -> intent.getStringExtra(ENTRY)?.let { id -> fillCard(id) } ?: finish()
            Mode.Passkeys -> step = Step.Content
        }
    }

    @Composable
    override fun Content() = when (mode) {
        Mode.Save -> if (adjusting) Confirm() else if (confirmation != null) SavedConfirmation(confirmation) else Confirm()
        Mode.Confirm -> if (adjusting || choosing) Confirm() else SavedConfirmation(confirmation)
        Mode.SmsCode -> Waiting()
        Mode.Passkeys -> TurnOnPasskeys()
        else -> asking?.let { Which(it) } ?: Picker(onPick = { id ->
            link(id)
            fill(id)
        })
    }

    @Composable
    private fun TurnOnPasskeys() {
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(stringResource(R.string.service_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.padding(bottom = 16.dp))
            PrimaryButton(
                text = stringResource(R.string.reminder_turn_on),
                onClick = {
                    PasswordService.choose(this@AutofillActivity)
                    finish()
                },
                tag = "turnOnPasskeys",
            )
        }
    }

    @Composable
    private fun Which(held: Held) {
        LaunchedEffect(held) {
            val expiring = held.choices.mapNotNull { it.expiresAt }.minOrNull() ?: return@LaunchedEffect
            delay((expiring - System.currentTimeMillis()).coerceAtLeast(0))
            runCatching { choices(held.entry) }.onSuccess { found -> if (found.isNotEmpty()) asking = Held(held.entry, found) }
        }
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(stringResource(R.string.autofill_which_field), style = MaterialTheme.typography.titleLarge, color = Palette.text, modifier = Modifier.padding(bottom = 4.dp))
            Text(held.entry.title, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.padding(bottom = 12.dp))
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.medium)
                    .background(Palette.raised)
                    .border(1.dp, Palette.muted.copy(alpha = 0.35f), MaterialTheme.shapes.medium),
            ) {
                held.choices.forEachIndexed { index, choice ->
                    if (index > 0) HorizontalDivider(color = Palette.muted.copy(alpha = 0.25f))
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clickable { fillOne(held.entry, choice) }
                            .padding(horizontal = 16.dp, vertical = 12.dp)
                            .testTag("fill:${choice.part.name.lowercase()}"),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(choice.label, style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                            Text(choice.shown, style = MaterialTheme.typography.titleMedium, color = Palette.text, fontFamily = if (choice.part == Part.Username) null else Mono)
                        }
                        choice.expiresAt?.let { SecondsLeft(it, choice.period) }
                    }
                }
            }
        }
    }

    private fun ask(id: String) {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val entry = TesseraApplication.of(this@AutofillActivity).vault.entries.value.firstOrNull { it.id == id }
            val found = entry?.let { runCatching { choices(it) }.onFailure { error -> Diagnostics.log("autofill", "could not list the fields of an entry", error) }.getOrNull() }
            if (entry == null || found.isNullOrEmpty()) {
                finish()
                return@launch
            }
            Diagnostics.log("autofill", "the same login was chosen again for a field it already filled, asking what goes in")
            asking = Held(entry, found)
            step = Step.Content
        }
    }

    private fun waitForCode() {
        step = Step.Content
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val code = withTimeoutOrNull(CODE_WAIT_MILLIS) {
                var found = SmsCodes.latest(length = if (form.digits) form.codes.size else null)
                while (found == null) {
                    delay(CODE_POLL_MILLIS)
                    found = SmsCodes.latest(length = if (form.digits) form.codes.size else null)
                }
                found
            }
            if (code == null) {
                val minutes = (CODE_WAIT_MILLIS / 60_000).toInt()
                Toast.makeText(this@AutofillActivity, resources.getQuantityString(R.plurals.autofill_no_code, minutes, minutes), Toast.LENGTH_SHORT).show()
                finish()
                return@launch
            }
            SmsCodes.markUsed(code.code)
            CodeNotifications.cancel(this@AutofillActivity, code.code)
            val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(
                if (code.app != null) getString(R.string.code_chip, code.code) else getString(R.string.sms_code),
                if (code.app != null) getString(R.string.code_chip_from, code.app) else code.sender,
            )
            TesseraAutofillService.filled(presentations, form, null, null, code.code)?.let { dataset ->
                TesseraApplication.of(this@AutofillActivity).vault.touchSession(form.target)
                deliver(dataset)
            }
            finish()
        }
    }

    @Composable
    private fun Waiting() {
        Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(Modifier.size(22.dp), color = Palette.accent, strokeWidth = 2.dp)
                Spacer(Modifier.width(14.dp))
                Text(stringResource(R.string.autofill_waiting_for_sms), style = MaterialTheme.typography.titleMedium, color = Palette.text, modifier = Modifier.testTag("waitingForCode"))
            }
            Text(
                stringResource(R.string.autofill_waiting_for_sms_hint),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
            )
            QuietButton(stringResource(R.string.autofill_cancel), onClick = { finish() }, modifier = Modifier.align(Alignment.End))
        }
    }

    private fun recent(id: String) {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val kept = withContext(Dispatchers.IO) { TesseraApplication.of(this@AutofillActivity).generated.find(id) }
            if (kept == null) {
                finish()
                return@launch
            }
            val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(getString(R.string.autofill_generated_password), "Tessera")
            TesseraAutofillService.filled(presentations, form, kept.username, kept.password, null)?.let { dataset ->
                TesseraApplication.of(this@AutofillActivity).vault.touchSession(form.target)
                deliver(dataset)
            }
            finish()
        }
    }

    private fun link(id: String) {
        val target = form.target
        val packageName = target.packageName?.takeIf { target.domain == null } ?: return
        val app = TesseraApplication.of(this)
        val vault = app.vault
        app.scope.launch {
            runCatching {
                val entry = vault.entries.value.firstOrNull { it.id == id } ?: return@runCatching
                if (!Matcher.linkable(entry, target)) {
                    Diagnostics.log("autofill", "not linking the app, it belongs to another site")
                    return@runCatching
                }
                val urls = vault.item(id).fields.firstOrNull { it.name == URLS }?.value.orEmpty()
                val address = "androidapp://$packageName"
                if (urls.lines().none { it.trim().equals(address, ignoreCase = true) }) {
                    vault.update(id, listOf(FieldValue(URLS, (urls.lines().filter { it.isNotBlank() } + address).joinToString("\n"), false)), entry.groupId)
                    Diagnostics.log("autofill", "linked the app")
                }
            }.onFailure { Diagnostics.log("autofill", "could not link the app", it) }
        }
    }

    private fun generateForSignup() {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val app = TesseraApplication.of(this@AutofillActivity)
            val password = runCatching { app.vault.generateForSignup() }.getOrElse {
                Diagnostics.log("autofill", "could not generate a password", it)
                finish()
                return@launch
            }
            val guess = form.guessLogin(form.target.domain != null && !form.target.viaApp)
            val name = guess.username
            val unlocked = app.vault.isUnlockedFor(form.target)
            runCatching { app.vault.keepGenerated(password, form.target.domain, form.target.packageName, name) }
                .onFailure { Diagnostics.log("autofill", "could not keep the generated password in the history", it) }
            var savedInInbox = false
            if (!unlocked) {
                val title = Matcher.title(this@AutofillActivity, form.target)
                runCatching {
                    app.vault.saveLocked(form.target.domain, form.target.packageName, title, name, password, Matcher.url(form.target), null, viaApp = form.target.viaApp)
                }.onSuccess {
                    savedInInbox = true
                    if (!app.vault.isHidden() && !app.vault.isHiddenLastSpace()) ConfirmedSaves.note(form.target, name, password)
                }.onFailure { Diagnostics.log("autofill", "could not keep the generated password in the inbox", it) }
            }
            val entry = if (unlocked && savesAtOnce()) runCatching { saveSignup(app, name.takeIf { guess.source != "app" }, password) }
                .onFailure { Diagnostics.log("autofill", "could not save the login of a generated password", it) }
                .getOrNull() else null
            Diagnostics.log("autofill", if (unlocked) "saved the generated password for ${form.target.domain ?: form.target.packageName} username=${name != null} from=${guess.source}" else "saved a generated password")
            PendingGenerated.note(form.target, form, name, password, savedInInbox, changing, signup, entry = entry)
            name?.let { RecentLogins.remember(form.target, it) }
            val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(getString(R.string.autofill_strong_password), "Tessera")
            val generatedForm = form.copy(codes = emptyList())
            TesseraAutofillService.generated(presentations, generatedForm, form.username, password, form.current)?.let { dataset ->
                app.vault.touchSession(form.target)
                deliver(dataset, keep = true)
            }
            finish()
        }
    }

    private fun savesAtOnce(): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA && !changing && form.network == null && !TesseraApplication.of(this).vault.isHidden()

    private suspend fun saveSignup(app: TesseraApplication, name: String?, password: String): String? {
        val vault = app.vault
        val earlier = PendingGenerated.saved(form.target)?.takeIf { it.form.passwords == form.passwords }
        val made = earlier?.entry?.let { id -> runCatching { vault.item(id) }.getOrNull() }
            ?.takeIf { item -> item.entry.trashed == null && item.fields.any { it.name == PASSWORD && it.value == earlier.password } }
        val saved = if (made != null) {
            val changes = listOfNotNull(FieldValue(PASSWORD, password, true), name?.let { FieldValue(USERNAME, it, false) })
            vault.update(made.entry.id, changes, made.entry.groupId)
            ConfirmedSaves.note(form.target, name ?: made.entry.username, password)
            SavedLogin(made.entry.id, made.entry.title, SaveResult.CREATED)
        } else {
            val match = TesseraAutofillService.match(this, form.target, name, password, signup = true)
            if (match.id != null || match.related > 0 && name == null) {
                Diagnostics.log("autofill", "a login of this target is known, the generated password waits for a decision")
                return null
            }
            val group = SaveDestinations.defaultGroup(vault.entries.value, vault.groups.value, form.target, app.settings.values.first().saveGroup)
            TesseraAutofillService.saveResult(this, form.target, name, password, signup = true, asNew = true, group = group)
        }
        Toast.makeText(this, TesseraAutofillService.savedMessage(this, saved), Toast.LENGTH_LONG).show()
        return saved.id
    }

    private fun autoSave() {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val app = TesseraApplication.of(this@AutofillActivity)
            val vault = app.vault
            val password = form.password.orEmpty()
            val name = login.trim().ifEmpty { null }
            val locked = !vault.isUnlockedFor(form.target)
            val site = form.network?.let { if (it.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, it) } ?: Matcher.title(this@AutofillActivity, form.target)
            fun saveFailed(error: Throwable) {
                Diagnostics.log("autofill", "could not save", error)
                Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, error), Toast.LENGTH_LONG).show()
                finish()
            }
            runCatching {
                if (locked) {
                    val known = withContext(Dispatchers.IO) { app.index.load() + app.locked.entries() }
                    val lockGroups = withContext(Dispatchers.IO) { app.index.groups() }
                    val cache = mutableMapOf<String, List<String>>()
                    val verified = { pkg: String -> Matcher.verifiedHosts(this@AutofillActivity, pkg, cache) }
                    if (form.network == null && form.usernames.isEmpty() && name == null) {
                        val related = SaveDestinations.related(known, form.target, verified)
                        if (related.size != 1) {
                            choosing = true
                            step = Step.Content
                            return@launch
                        }
                    }
                    val destination = if (form.network != null) null else {
                        val found = if (form.usernames.isEmpty() && name == null) SaveDestinations.related(known, form.target, verified).firstOrNull()
                        else SaveDestinations.lockedMatch(known, form.target, login.trim(), verified)
                        if (found != null) SaveDestination.Update(found.id, found.title, found.groupId)
                        else SaveDestination.New(SaveDestinations.defaultGroup(known, lockGroups, form.target, app.settings.values.first().saveGroup, verified))
                    }
                    val update = (destination as? SaveDestination.Update)?.id
                    val group = (destination as? SaveDestination.New)?.groupId
                    val asNew = destination is SaveDestination.New
                    val record = vault.saveLocked(
                        form.target.domain,
                        form.target.packageName,
                        site,
                        name,
                        password,
                        Matcher.url(form.target),
                        null,
                        update,
                        group,
                        asNew,
                        viaApp = form.target.viaApp,
                    )
                    if (!vault.isHidden() && !vault.isHiddenLastSpace()) ConfirmedSaves.note(form.target, name, password)
                    val updated = destination is SaveDestination.Update
                    val shown = (destination as? SaveDestination.Update)?.title ?: site
                    val shownName = if (updated) known.firstOrNull { it.id == update }?.username ?: name else name
                    Confirmation(shown, shownName, if (updated) SaveResult.UPDATED_PASSWORD else SaveResult.CREATED, record = record, destination = destination)
                } else if (form.network != null) {
                    val saved = TesseraAutofillService.saveNetwork(this@AutofillActivity, form.target, form.network!!, password)
                    Diagnostics.log("autofill", "saved: ${saved.result.name.lowercase()}")
                    Confirmation(saved.title.ifEmpty { site }, null, saved.result, saved = saved)
                } else {
                    val match = TesseraAutofillService.match(this@AutofillActivity, form.target, name, password, form.current, form.registration, changing, RecentLogins.recall(form.target)?.entryId)
                    if (form.usernames.isEmpty() && name == null && match?.id == null) {
                        choosing = true
                        step = Step.Content
                        return@launch
                    }
                    val entries = vault.entries.value
                    val groups = vault.groups.value
                    val destination = SaveDestinations.choose(match, entries, groups, form.target, app.settings.values.first().saveGroup, false, login.trim())
                    val update = (destination as? SaveDestination.Update)?.id
                    val group = (destination as? SaveDestination.New)?.groupId
                    val asNew = destination is SaveDestination.New
                    val snapshot = update?.let { id ->
                        runCatching { vault.item(id) }.getOrNull()?.let { item ->
                            UndoSnapshot(id, item.fields.map { FieldValue(it.name, it.value, it.protected) }, item.entry.groupId)
                        }
                    }
                    Diagnostics.log(
                        "autofill",
                        "confirmed the save for ${form.target.domain ?: form.target.packageName} username=${name != null} source=$loginSource new=$asNew update=${update != null} group=${group != null} from=system locked=false",
                    )
                    val saved = TesseraAutofillService.saveResult(
                        this@AutofillActivity,
                        form.target,
                        name,
                        password,
                        form.current,
                        form.network,
                        form.registration,
                        changing,
                        RecentLogins.recall(form.target)?.entryId,
                        asNew,
                        update,
                        group,
                    )
                    Diagnostics.log("autofill", "saved: ${saved.result.name.lowercase()}")
                    val shownName = if (SavedOutcomes.updated(saved.result)) vault.entries.value.firstOrNull { it.id == saved.id }?.username ?: name else name
                    Confirmation(saved.title.ifEmpty { site }, shownName, saved.result, saved = saved, snapshot = snapshot, destination = destination)
                }
            }.onSuccess { result ->
                val _ = app.vault.touchSession(form.target)
                RecentLogins.forget(form.target)
                confirmation = result
                adjusting = false
                choosing = false
                step = Step.Content
            }.onFailure { saveFailed(it) }
        }
    }

    @Composable
    private fun OutcomeSubtitle(title: String, username: String?, modifier: Modifier = Modifier) {
        val style = MaterialTheme.typography.bodyMedium
        val measurer = rememberTextMeasurer()
        if (username.isNullOrEmpty()) {
            Text(title, style = style, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = modifier.testTag("saveSubtitle"))
            return
        }
        val separator = " · "
        BoxWithConstraints(modifier.fillMaxWidth()) {
            val maxWidth = constraints.maxWidth
            val shown = remember(title, username, maxWidth) {
                fun fits(candidate: String) = !measurer.measure(AnnotatedString(candidate), style = style, maxLines = 1, softWrap = false, constraints = Constraints(maxWidth = maxWidth)).hasVisualOverflow
                val full = title + separator + username
                if (maxWidth == Constraints.Infinity || fits(full)) return@remember full
                var low = 0
                var high = username.length
                var best: String? = null
                while (low <= high) {
                    val keep = (low + high) / 2
                    val head = (keep + 1) / 2
                    val tail = keep - head
                    val candidate = title + separator + username.take(head) + "…" + username.takeLast(tail)
                    if (fits(candidate)) {
                        best = candidate
                        low = keep + 1
                    } else {
                        high = keep - 1
                    }
                }
                best ?: full
            }
            Text(shown, style = style, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag("saveSubtitle"))
        }
    }

    @Composable
    private fun SavedConfirmation(saved: Confirmation?) {
        if (saved == null) return
        LaunchedEffect(saved) {
            delay(6000)
            finish()
        }
        val titleText = when (saved.result) {
            SaveResult.UPDATED_PASSWORD -> stringResource(R.string.autofill_updated_title)
            SaveResult.ADDED_LOGIN -> stringResource(R.string.autofill_login_updated_title)
            SaveResult.ALREADY_HAS_PASSWORD -> stringResource(R.string.autofill_already_has_password, saved.title)
            else -> stringResource(R.string.autofill_saved_title)
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Mark(20.dp)
                Spacer(Modifier.width(8.dp))
                Text(
                    titleText,
                    style = MaterialTheme.typography.titleMedium,
                    color = Palette.text,
                    modifier = Modifier.testTag("saveConfirmed"),
                )
            }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                OutcomeSubtitle(saved.title, saved.username)
                if (saved.result == SaveResult.UPDATED_PASSWORD) {
                    Text(
                        stringResource(R.string.autofill_history_hint),
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.muted,
                        modifier = Modifier.testTag("saveHistory"),
                    )
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .clip(MaterialTheme.shapes.small)
                        .clickable(role = Role.Button) { adjusting = true }
                        .padding(horizontal = 14.dp, vertical = 10.dp)
                        .testTag("saveChange"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(stringResource(R.string.autofill_change), style = MaterialTheme.typography.labelLarge, color = Palette.accent)
                }
                Spacer(Modifier.width(10.dp))
                Box(
                    Modifier
                        .clip(MaterialTheme.shapes.small)
                        .clickable(role = Role.Button) { undo(saved) }
                        .padding(horizontal = 14.dp, vertical = 10.dp)
                        .testTag("saveUndo"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(stringResource(R.string.autofill_undo), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                }
            }
        }
    }

    private suspend fun undoBeforeSave(app: TesseraApplication, saved: Confirmation, destination: SaveDestination?) {
        val vault = app.vault
        if (saved.record != null) {
            app.locked.remove(listOf(saved.record.substringBefore(':')), emptyMap())
            runCatching { vault.discardLocked(saved.record) }.onFailure { Diagnostics.log("autofill", "could not discard the locked save", it) }
            return
        }
        val result = saved.saved ?: return
        val targetId = (destination as? SaveDestination.Update)?.id
        suspend fun undo(work: suspend () -> Unit) {
            try {
                work()
            } catch (locked: TesseraException.Locked) {
                Diagnostics.log("autofill", "the vault is locked, keeping the save confirmed a moment ago")
            }
        }
        when (result.result) {
            SaveResult.CREATED -> if (destination == null || destination is SaveDestination.New) undo { vault.purge(result.id) }
            SaveResult.UPDATED_PASSWORD, SaveResult.ADDED_LOGIN -> {
                val snapshot = saved.snapshot
                if (snapshot != null && targetId != snapshot.id) undo { vault.update(snapshot.id, snapshot.fields, snapshot.group) }
            }
            SaveResult.ALREADY_HAS_PASSWORD -> Unit
        }
    }

    private fun undo(saved: Confirmation) {
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val app = TesseraApplication.of(this@AutofillActivity)
            runCatching { undoBeforeSave(app, saved, null) }
                .onSuccess { Diagnostics.log("autofill", "undid the save") }
                .onFailure { Diagnostics.log("autofill", "could not undo the save", it) }
            finish()
        }
    }

    @Composable
    private fun Confirm() {
        val app = TesseraApplication.of(this)
        val vault = app.vault
        val title = form.network?.let { if (it.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, it) }
            ?: Matcher.title(this@AutofillActivity, form.target)
        val websites = Matcher.websites(this@AutofillActivity, form.target)
        val secret = form.password.orEmpty()
        val locked = !vault.isUnlockedFor(form.target)
        val entries by vault.entries.collectAsStateWithLifecycle()
        val groups by vault.groups.collectAsStateWithLifecycle()
        val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
        val plan by produceState<Plan>(Plan(), login, locked) {
            value = if (form.network != null) {
                Plan(ready = true)
            } else {
                withContext(Dispatchers.IO) {
                    val cache = mutableMapOf<String, List<String>>()
                    val verified = { pkg: String -> Matcher.verifiedHosts(this@AutofillActivity, pkg, cache) }
                    if (locked) {
                        val known = app.index.load() + app.locked.entries()
                        Plan(ready = true, entries = known, groups = app.index.groups(), related = SaveDestinations.related(known, form.target, verified))
                    } else {
                        val found = if (secret.isNotEmpty()) {
                            runCatching {
                                TesseraAutofillService.match(
                                    this@AutofillActivity,
                                    form.target,
                                    login.trim().ifEmpty { null },
                                    secret,
                                    form.current,
                                    form.registration,
                                    changing,
                                    RecentLogins.recall(form.target)?.entryId,
                                )
                            }.getOrNull()
                        } else {
                            null
                        }
                        val known = app.vault.entries.value
                        Plan(ready = true, match = found, related = SaveDestinations.related(known, form.target, verified))
                    }
                }
            }
        }
        val poolEntries = if (locked) plan.entries else entries
        val poolGroups = if (locked) plan.groups else groups
        val fallback = remember(plan, poolEntries, poolGroups, settings.saveGroup, locked, login) {
            if (locked) {
                val name = login.trim()
                val found = if (name.isEmpty()) {
                    if (form.usernames.isEmpty() && plan.related.size == 1) plan.related.first() else null
                } else {
                    plan.related.firstOrNull { it.username?.equals(name, ignoreCase = true) == true }
                }
                if (found != null) SaveDestination.Update(found.id, found.title, found.groupId)
                else SaveDestination.New(SaveDestinations.defaultGroup(poolEntries, poolGroups, form.target, settings.saveGroup))
            } else {
                SaveDestinations.choose(plan.match, poolEntries, poolGroups, form.target, settings.saveGroup, false, login)
            }
        }
        val mustChoose = form.network == null && (plan.match?.choice == true || (locked && form.usernames.isEmpty() && login.trim().isEmpty() && plan.related.size > 1))
        var chosen by remember { mutableStateOf<SaveDestination?>(if (adjusting || choosing) confirmation?.destination else null) }
        val destination = if (form.network == null) chosen?.takeIf { SaveDestinations.valid(it, poolEntries, poolGroups) } ?: (if (mustChoose) null else fallback) else null
        val matched = if (form.network == null) {
            if (locked) {
                val name = login.trim()
                if (name.isEmpty()) {
                    if (form.usernames.isEmpty() && plan.related.size == 1) plan.related.first() else null
                } else {
                    plan.related.firstOrNull { it.username?.equals(name, ignoreCase = true) == true }
                }
            } else {
                plan.match?.id?.let { id -> poolEntries.firstOrNull { it.id == id } }
            }
        } else {
            null
        }
        val updateOptions = if (form.network == null) (listOfNotNull(matched) + plan.related).distinctBy { it.id } else emptyList()
        var picking by remember { mutableStateOf(false) }
        var creatingGroup by remember { mutableStateOf(false) }
        var showingRecent by remember { mutableStateOf(false) }
        var sheetTouched by remember { mutableStateOf(false) }
        val generated by TesseraApplication.of(this@AutofillActivity).generated.items.collectAsStateWithLifecycle()
        LaunchedEffect(Unit) { vault.refreshGeneratedList() }
        LaunchedEffect(locked) {
            if (locked) {
                showingRecent = false
                chosenRecent = null
            }
        }
        LaunchedEffect(mustChoose, chosen) { if (mustChoose && chosen == null) picking = true }
        if (picking) BackHandler { if (destination != null) picking = false else finish() }
        if (showingRecent) BackHandler { showingRecent = false }
        val allowNew = login.trim().isNotEmpty()
        val passwordOnly = form.usernames.isEmpty()
        val uncaptured = form.password == null && chosenRecent == null
        val reason = when {
            uncaptured -> stringResource(R.string.reason_save_password)
            form.network != null -> null
            destination == null -> stringResource(R.string.reason_save_destination)
            destination is SaveDestination.New && login.trim().isEmpty() && passwordOnly -> stringResource(R.string.reason_save_username)
            else -> null
        }
        val enabled = reason == null
        val general = stringResource(R.string.entry_general)
        val groupName: (String?) -> String = { id -> poolGroups.firstOrNull { it.id == id }?.name ?: general }
        val newLabel = stringResource(R.string.autofill_destination_new)
        val destinationText = when (val current = destination) {
            is SaveDestination.Update -> stringResource(R.string.autofill_destination_update, current.title, groupName(current.groupId))
            is SaveDestination.New -> newLabel
            null -> ""
        }
        val newGroupId = (destination as? SaveDestination.New)?.groupId ?: SaveDestinations.defaultGroup(poolEntries, poolGroups, form.target, settings.saveGroup)
        val primaryText = if (destination is SaveDestination.Update) stringResource(R.string.autofill_save_update) else stringResource(R.string.autofill_save_confirm)
        fun pick(result: SaveDestination) {
            chosen = result
            picking = false
            if (result is SaveDestination.New && !vault.isHidden()) lifecycleScope.launch(Dispatchers.Main.immediate) { app.settings.setSaveGroup(result.groupId) }
        }
        if (creatingGroup) {
            val veil = remember { Veil() }
            CompositionLocalProvider(LocalVeil provides veil) {
                NewGroupDialog(
                    onDismiss = { creatingGroup = false },
                    onMessage = { Toast.makeText(this@AutofillActivity, it, Toast.LENGTH_SHORT).show() },
                    onCreated = { id, _ ->
                        creatingGroup = false
                        pick(SaveDestination.New(id))
                    },
                )
            }
        }
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            SaveHeader(title, websites, onDone = when {
                picking && destination != null -> ({ picking = false })
                showingRecent -> ({ showingRecent = false })
                else -> null
            })
            if (picking) {
                PickerPanel(
                    matches = updateOptions,
                    destination = destination,
                    newLabel = newLabel,
                    newGroupId = newGroupId,
                    groupName = groupName,
                    onUpdate = { entry -> pick(SaveDestination.Update(entry.id, entry.title, entry.groupId)) },
                    onNew = { pick(SaveDestination.New(it)) },
                    allowNew = allowNew,
                )
            } else if (showingRecent) {
                RecentPasswordsList(
                    items = generated,
                    onUse = { item ->
                        chosenRecent = item
                        showingRecent = false
                        sheetTouched = true
                    },
                    onCopy = { item ->
                        Clipboard.copy(this@AutofillActivity, item.password, sensitive = true)
                        Toast.makeText(this@AutofillActivity, getString(R.string.generated_copied), Toast.LENGTH_SHORT).show()
                    },
                )
            } else {
                if (form.network == null) {
                    TesseraTextField(
                        value = login,
                        onValueChange = {
                            login = it
                            sheetTouched = true
                        },
                        label = stringResource(R.string.autofill_login_field),
                        keyboardType = KeyboardType.Email,
                        imeAction = ImeAction.Done,
                        onDone = { if (enabled) save(destination) },
                        tag = "saveLogin",
                    )
                    DestinationButton(destinationText, (destination as? SaveDestination.Update)?.title, onClick = { picking = true })
                    if (SaveDestinations.offersGroupChoice(destination, locked, poolGroups)) {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            SectionLabel(stringResource(R.string.edit_group))
                            GroupChoiceRow(
                                groups = poolGroups,
                                selectedGroup = (destination as SaveDestination.New).groupId,
                                active = true,
                                onPick = { id -> pick(SaveDestination.New(id)) },
                                onNewGroup = if (locked) null else ({ creatingGroup = true }),
                            )
                        }
                    }
                    if (destination is SaveDestination.Update) {
                        Text(
                            stringResource(R.string.autofill_history_hint),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.muted,
                            modifier = Modifier.testTag("saveHistoryHint"),
                        )
                    }
                    if (locked) {
                        Text(
                            stringResource(R.string.autofill_sheet_locked),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.muted,
                            modifier = Modifier.testTag("saveLocked"),
                        )
                    }
                    if (!locked && generated.isNotEmpty()) {
                        val chosen = chosenRecent
                        Text(
                            if (chosen != null) stringResource(R.string.recent_passwords_chosen, recentTitle(chosen)) else stringResource(R.string.generated_title),
                            style = if (chosen != null) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.labelLarge,
                            color = Palette.accent,
                            modifier = Modifier
                                .clip(MaterialTheme.shapes.small)
                                .clickable(role = Role.Button) { showingRecent = true }
                                .padding(horizontal = 4.dp, vertical = 8.dp)
                                .testTag(if (chosen != null) "saveChosenRecent" else "saveRecent"),
                        )
                    }
                } else {
                    Text(stringResource(R.string.autofill_save_password_hint), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                }
            }
            if (!showingRecent) {
                DisabledReason(reason.orEmpty(), tag = "saveReason", show = reason != null && (uncaptured || destination == null || sheetTouched))
                SaveButtons(primaryText, enabled, onPrimary = { save(destination) }, onDismiss = { finish() })
            }
        }
    }

    @Composable
    private fun SaveHeader(title: String, websites: List<String>, onDone: (() -> Unit)? = null) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Mark(20.dp)
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.autofill_save_heading), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                if (onDone != null) {
                    Spacer(Modifier.weight(1f))
                    Text(
                        stringResource(R.string.setup_done),
                        style = MaterialTheme.typography.labelLarge,
                        color = Palette.accent,
                        modifier = Modifier.clip(MaterialTheme.shapes.extraSmall).clickable(role = Role.Button, onClick = onDone).padding(horizontal = 8.dp, vertical = 4.dp).testTag("pickerDone"),
                    )
                }
            }
            Spacer(Modifier.height(22.dp))
            Box(Modifier.testTag("saveTargetTile")) { Avatar(title, size = 64.dp, websites = websites) }
            Spacer(Modifier.height(12.dp))
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                color = Palette.text,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp).testTag("saveTarget"),
            )
            Spacer(Modifier.height(8.dp))
        }
    }

    @Composable
    private fun DestinationButton(text: String, title: String?, onClick: () -> Unit) {
        val shape = MaterialTheme.shapes.small
        val style = MaterialTheme.typography.bodyLarge
        val measurer = rememberTextMeasurer()
        Row(
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(Palette.raised)
                .border(1.dp, Palette.outline, shape)
                .clickable(role = Role.Button, onClick = onClick)
                .padding(start = 16.dp, end = 10.dp, top = 14.dp, bottom = 14.dp)
                .testTag("saveDestination"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BoxWithConstraints(Modifier.weight(1f)) {
                val maxWidth = constraints.maxWidth
                val shown = remember(text, title, maxWidth) {
                    if (title.isNullOrEmpty() || maxWidth == Constraints.Infinity) return@remember text
                    val full = measurer.measure(AnnotatedString(text), style = style, maxLines = 1, softWrap = false, constraints = Constraints(maxWidth = maxWidth))
                    if (!full.hasVisualOverflow && full.size.width <= maxWidth) return@remember text
                    val start = text.indexOf(title)
                    if (start < 0) return@remember text
                    val prefix = text.substring(0, start)
                    val rest = text.substring(start + title.length)
                    val sep = rest.indexOf('›')
                    val suffix = (if (sep >= 0) rest.substring(0, sep) else rest).trimEnd()
                    fun fits(candidate: String) = !measurer.measure(AnnotatedString(candidate), style = style, maxLines = 1, softWrap = false, constraints = Constraints(maxWidth = maxWidth)).hasVisualOverflow
                    var low = 0
                    var high = title.length
                    while (low < high) {
                        val mid = (low + high + 1) / 2
                        if (fits(prefix + title.substring(0, mid).trimEnd() + "…" + suffix)) low = mid else high = mid - 1
                    }
                    prefix + title.substring(0, low).trimEnd() + "…" + suffix
                }
                Text(shown, style = style, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Icon(Icons.Rounded.ExpandMore, contentDescription = null, tint = Palette.faint)
        }
    }

    @Composable
    private fun SaveButtons(primary: String, enabled: Boolean, onPrimary: () -> Unit, onDismiss: () -> Unit) {
        val shape = MaterialTheme.shapes.small
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier
                    .height(46.dp)
                    .widthIn(min = 88.dp)
                    .clip(shape)
                    .border(1.dp, Palette.outline, shape)
                    .clickable(onClick = onDismiss)
                    .padding(horizontal = 16.dp)
                    .testTag("saveNotNow"),
                contentAlignment = Alignment.Center,
            ) {
                Text(stringResource(R.string.autofill_save_not_now), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
            }
            Spacer(Modifier.width(10.dp))
            Box(
                Modifier
                    .height(46.dp)
                    .widthIn(min = 88.dp)
                    .clip(shape)
                    .background(if (enabled) Palette.accent else Palette.raised)
                    .clickable(enabled = enabled, onClick = onPrimary)
                    .padding(horizontal = 18.dp)
                    .testTag("saveConfirm"),
                contentAlignment = Alignment.Center,
            ) {
                Text(primary, style = MaterialTheme.typography.labelLarge, color = if (enabled) Color.White else Palette.faint)
            }
        }
    }

    @Composable
    private fun AddTile() {
        val shape = MaterialTheme.shapes.extraSmall
        Box(
            Modifier.size(34.dp).clip(shape).background(Palette.raised).border(1.dp, Palette.outline, shape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Add, contentDescription = null, tint = Palette.muted, modifier = Modifier.size(18.dp))
        }
    }

    @Composable
    private fun DestinationOption(
        title: String,
        detail: String,
        icon: @Composable () -> Unit,
        checked: Boolean,
        onClick: () -> Unit,
        tag: String,
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.RadioButton, onClick = onClick)
                .padding(horizontal = 14.dp, vertical = 10.dp)
                .testTag(tag),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            icon()
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(detail, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
            }
            Spacer(Modifier.width(12.dp))
            SelectionMark(checked)
        }
    }

    @Composable
    private fun PickerPanel(
        matches: List<Entry>,
        destination: SaveDestination?,
        newLabel: String,
        newGroupId: String?,
        groupName: (String?) -> String,
        onUpdate: (Entry) -> Unit,
        onNew: (String?) -> Unit,
        allowNew: Boolean = true,
    ) {
        val shape = MaterialTheme.shapes.medium
        Column(
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(Palette.raised)
                .border(1.dp, Palette.outline, shape)
                .testTag("destinationPicker"),
        ) {
            matches.forEach { entry ->
                val checked = destination is SaveDestination.Update && destination.id == entry.id
                DestinationOption(stringResource(R.string.autofill_picker_update, entry.title), groupName(entry.groupId), { Avatar(entry.title, size = 34.dp, websites = entry.urls) }, checked, { onUpdate(entry) }, if (checked) "pickUpdate" else "pickUpdate:${entry.id}")
                HorizontalDivider(color = Palette.outline)
            }
            if (allowNew) {
                DestinationOption(newLabel, groupName(newGroupId), { AddTile() }, destination is SaveDestination.New, { onNew(newGroupId) }, "pickNew")
            }
        }
    }

    @Composable
    private fun GroupChoiceRow(
        groups: List<GroupInfo>,
        selectedGroup: String?,
        active: Boolean,
        onPick: (String?) -> Unit,
        onNewGroup: (() -> Unit)?,
    ) {
        val scroll = rememberScrollState()
        val fade by remember { derivedStateOf { scroll.canScrollForward } }
        val fadeWidth = 36.dp
        val fadeColor = Palette.raised
        Box(
            Modifier
                .fillMaxWidth()
                .drawWithContent {
                    drawContent()
                    if (fade) {
                        val width = fadeWidth.toPx()
                        drawRect(
                            brush = Brush.horizontalGradient(listOf(Color.Transparent, fadeColor), startX = size.width - width, endX = size.width),
                            topLeft = Offset(size.width - width, 0f),
                            size = Size(width, size.height),
                        )
                    }
                },
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .horizontalScroll(scroll)
                    .padding(vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Pill(stringResource(R.string.entry_general), active && selectedGroup == null, { onPick(null) }, tag = "pickGroup:none")
                groups.forEach { group ->
                    Pill(group.name, active && selectedGroup == group.id, { onPick(group.id) }, tag = "pickGroup:${group.name}")
                }
                if (onNewGroup != null) Pill(stringResource(R.string.edit_new_group_pill), false, onNewGroup, tag = "pickGroup:new")
            }
        }
    }

    private fun save(destination: SaveDestination? = null) {
        val password = chosenRecent?.password ?: form.password
        if (password.isNullOrEmpty()) {
            Diagnostics.log("autofill", "the save sheet got no password")
            finish()
            return
        }
        step = Step.Working
        val name = login.trim().ifEmpty { null }
        val app = TesseraApplication.of(this@AutofillActivity)
        val vault = app.vault
        val locked = !vault.isUnlockedFor(form.target)
        val update = (destination as? SaveDestination.Update)?.id
        val group = (destination as? SaveDestination.New)?.groupId
        val asNew = destination is SaveDestination.New
        val site = form.network?.let { if (it.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, it) } ?: Matcher.title(this@AutofillActivity, form.target)
        Diagnostics.log("autofill", "confirmed the save in the sheet locked=$locked")
        val pending = confirmation?.takeIf { adjusting }
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching {
                if (pending != null) undoBeforeSave(app, pending, destination)
                if (locked) {
                    val known = withContext(Dispatchers.IO) { app.index.load() + app.locked.entries() }
                    val title = Matcher.title(this@AutofillActivity, form.target)
                    val origin = withContext(Dispatchers.IO) { app.generated.load().firstOrNull { it.password == password } }
                    val record = vault.saveLocked(form.target.domain, form.target.packageName, title, name, password, Matcher.url(form.target), origin, update, group, asNew, viaApp = form.target.viaApp)
                    if (!vault.isHidden() && !vault.isHiddenLastSpace()) ConfirmedSaves.note(form.target, name, password)
                    val updated = destination is SaveDestination.Update
                    val shown = (destination as? SaveDestination.Update)?.title ?: title
                    val shownName = if (updated) known.firstOrNull { it.id == update }?.username ?: name else name
                    Confirmation(shown, shownName, if (updated) SaveResult.UPDATED_PASSWORD else SaveResult.CREATED, record = record, destination = destination)
                } else {
                    val snapshot = update?.let { id ->
                        runCatching { vault.item(id) }.getOrNull()?.let { item ->
                            UndoSnapshot(id, item.fields.map { FieldValue(it.name, it.value, it.protected) }, item.entry.groupId)
                        }
                    }
                    val saved = if (form.network != null) {
                        TesseraAutofillService.saveNetwork(this@AutofillActivity, form.target, form.network!!, password)
                    } else {
                        TesseraAutofillService.saveResult(
                            this@AutofillActivity,
                            form.target,
                            name,
                            password,
                            form.current,
                            form.network,
                            form.registration,
                            changing,
                            RecentLogins.recall(form.target)?.entryId,
                            asNew,
                            update,
                            group,
                        )
                    }
                    Diagnostics.log("autofill", "saved: ${saved.result.name.lowercase()}")
                    val shownName = if (SavedOutcomes.updated(saved.result)) vault.entries.value.firstOrNull { it.id == saved.id }?.username ?: name else if (form.network != null) null else name
                    Confirmation(saved.title.ifEmpty { site }, shownName, saved.result, saved = saved, snapshot = snapshot, destination = destination)
                }
            }
                .onSuccess { result ->
                    val _ = app.vault.touchSession(form.target)
                    RecentLogins.forget(form.target)
                    setResult(RESULT_OK)
                    confirmation = result
                    adjusting = false
                    choosing = false
                    step = Step.Content
                }
                .onFailure {
                    Diagnostics.log("autofill", "could not save", it)
                    Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
                    setResult(RESULT_OK)
                    finish()
                }
        }
    }

    private fun fill(id: String) {
        val targets = form.usernames + form.passwords + form.codes
        if (Filled.again(id, targets)) {
            ask(id)
            return
        }
        val app = TesseraApplication.of(this)
        val vault = app.vault
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            var used: String? = null
            runCatching {
                val item = runCatching { vault.item(id) }.getOrNull()
                    ?: withContext(Dispatchers.IO) { app.locked.resolved(id) }?.let { resolved -> vault.item(resolved) }
                if (item != null) {
                    val fields = item.fields.associate { it.name to it.value }
                    val code = if (item.entry.hasTotp) vault.totp(item.entry.id).code else null
                    if (code != null && form.codes.isEmpty()) copyCode(code)
                    val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(item.entry.title, item.entry.username ?: "Tessera", icon = entryTile(this@AutofillActivity, item.entry.title, item.entry.urls))
                    RecentLogins.remember(form.target, item.entry.username, item.entry.id)
                    used = item.entry.id
                    TesseraAutofillService.filled(presentations, form, fields[USERNAME], fields[PASSWORD], code)
                } else {
                    val draft = withContext(Dispatchers.IO) { app.locked.find(id) } ?: throw TesseraException.NotFound()
                    val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(draft.title, draft.username ?: "Tessera", icon = entryTile(this@AutofillActivity, draft.title, listOf(draft.url)))
                    RecentLogins.remember(form.target, draft.username, id)
                    TesseraAutofillService.filled(presentations, form, draft.username, draft.password, null)
                }
            }.onSuccess { dataset ->
                if (dataset != null) {
                    used?.let { vault.markUsed(it) }
                    Filled.note(id, targets)
                    vault.touchSession(form.target)
                    deliver(dataset)
                } else {
                    Toast.makeText(this@AutofillActivity, getString(R.string.autofill_nothing_to_fill), Toast.LENGTH_SHORT).show()
                }
            }.onFailure {
                if (it !is TesseraException.NotFound) Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
            }
            finish()
        }
    }

    private fun copyCode(code: String) {
        Clipboard.copy(this, code, sensitive = true)
        Toast.makeText(this, getString(R.string.autofill_code_copied), Toast.LENGTH_SHORT).show()
    }

    private fun fillCard(id: String) {
        val vault = TesseraApplication.of(this).vault
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val item = vault.item(id)
                val fields = item.fields.associate { it.name to it.value }
                val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(item.entry.title, fields[CARD_NUMBER]?.let { maskedValue(CARD_NUMBER, it) } ?: getString(R.string.kind_card), icon = entryTile(this@AutofillActivity, item.entry.title, item.entry.urls))
                TesseraAutofillService.card(presentations, form.cards, fields)
            }.onSuccess { dataset ->
                if (dataset != null) {
                    vault.markUsed(id)
                    if (!vault.isHidden()) RecentCards.remember(form.target, id)
                    Diagnostics.log("autofill", "filled a card into ${form.cards.size} fields")
                    vault.touchSession(form.target)
                    deliver(dataset)
                } else {
                    Toast.makeText(this@AutofillActivity, getString(R.string.autofill_nothing_to_fill), Toast.LENGTH_SHORT).show()
                }
            }.onFailure {
                if (it !is TesseraException.NotFound) Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
            }
            finish()
        }
    }

    private suspend fun choices(entry: Entry): List<Choice> {
        val vault = TesseraApplication.of(this).vault
        val fields = vault.item(entry.id).fields.associate { it.name to it.value }
        return listOfNotNull(
            fields[USERNAME]?.takeIf { it.isNotEmpty() }?.let { Choice(Part.Username, getString(R.string.field_username), it, it) },
            fields[PASSWORD]?.takeIf { it.isNotEmpty() }?.let { Choice(Part.Password, getString(R.string.field_password), HIDDEN, it) },
            vault.totp(entry.id).takeIf { entry.hasTotp }?.let {
                Choice(Part.Code, getString(R.string.item_one_time_code), it.code, it.code, System.currentTimeMillis() + it.remaining.toLong() * 1000, it.period.toLong())
            },
        )
    }

    private fun fillOne(entry: Entry, choice: Choice) {
        val target = form.focused ?: (form.codes + form.usernames + form.passwords).firstOrNull()
        if (target == null) {
            Toast.makeText(this, getString(R.string.autofill_nothing_to_fill), Toast.LENGTH_SHORT).show()
            finish()
            return
        }
        val vault = TesseraApplication.of(this).vault
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching { if (choice.part == Part.Code) vault.totp(entry.id).code else choice.value }
                .onSuccess { value ->
                    val boxes = choice.part == Part.Code && form.digits && target in form.codes
                    val only = form.copy(
                        usernames = listOf(target).filter { choice.part == Part.Username },
                        passwords = listOf(target).filter { choice.part == Part.Password },
                        codes = if (boxes) form.codes else listOf(target).filter { choice.part == Part.Code },
                        digits = boxes,
                    )
                    val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(entry.title, choice.label, icon = entryTile(this@AutofillActivity, entry.title, entry.urls))
                    val dataset = when (choice.part) {
                        Part.Username -> TesseraAutofillService.filled(presentations, only, value, null, null)
                        Part.Password -> TesseraAutofillService.filled(presentations, only, null, value, null)
                        Part.Code -> TesseraAutofillService.filled(presentations, only, null, null, value)
                    }
                    if (dataset != null) {
                        vault.markUsed(entry.id)
                        Filled.note(entry.id, only.usernames + only.passwords + only.codes)
                        if (choice.part == Part.Password && entry.hasTotp) runCatching { copyCode(vault.totp(entry.id).code) }
                            .onFailure { Diagnostics.log("autofill", "could not copy the one-time code after the password", it) }
                        if (choice.part == Part.Username) RecentLogins.remember(form.target, value, entry.id)
                        Diagnostics.log("autofill", "filled the ${choice.part.name.lowercase()} of one entry into one field")
                        vault.touchSession(form.target)
                        deliver(dataset)
                    }
                }
                .onFailure { Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show() }
            finish()
        }
    }

    @Composable
    private fun HeldEntry(entry: Entry, onPick: (String) -> Unit) {
        var found by remember { mutableStateOf<List<Choice>>(emptyList()) }
        var held by remember { mutableStateOf(false) }
        HoldMenu(
            actionLabel = stringResource(R.string.autofill_which_field),
            choices = {
                found = runCatching { choices(entry) }.onFailure { Diagnostics.log("autofill", "could not list the fields of an entry", it) }.getOrDefault(emptyList())
                found.map { HoldChoice(it.label, it.shown, it.part != Part.Username, "fill:${it.part.name.lowercase()}", it.expiresAt, it.period) }
            },
            onChoose = { index -> found.getOrNull(index)?.let { fillOne(entry, it) } },
            onOpenChange = { held = it },
        ) { modifier -> EntryChoice(entry, tag = "choose:${entry.title}", modifier = modifier, held = held) { onPick(entry.id) } }
    }

    @Composable
    private fun Picker(onPick: (String) -> Unit) {
        val vault = TesseraApplication.of(this).vault
        val entries by vault.entries.collectAsStateWithLifecycle()
        val groups by vault.groups.collectAsStateWithLifecycle()
        var query by remember { mutableStateOf("") }
        var group by remember { mutableStateOf(ALL_GROUPS) }
        val logins = entries.filter { it.kind == Kind.LOGIN }
        val matches = remember(logins) { Matcher.hinted(logins, form.target) { pkg -> Matcher.verifiedHosts(this@AutofillActivity, pkg) } }
        val tabs = rememberGroupTabs(groups, group) { group = it }
        fun report(error: Throwable) {
            Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, error), Toast.LENGTH_SHORT).show()
        }
        Column(Modifier.heightIn(max = 560.dp)) {
            Text(
                stringResource(R.string.autofill_fill, Matcher.title(this@AutofillActivity, form.target)),
                style = MaterialTheme.typography.titleLarge,
                color = Palette.text,
                modifier = Modifier.padding(start = 20.dp, bottom = 12.dp),
            )
            TesseraTextField(
                query,
                { query = it },
                stringResource(R.string.autofill_search),
                modifier = Modifier.padding(horizontal = 20.dp),
                imeAction = ImeAction.Search,
                onDone = {
                    val key = tabs.key(tabs.pager.currentPage)
                    val filter = if (query.isNotBlank()) GroupFilter.All else groupFilter(key)
                    lifecycleScope.launch(Dispatchers.Main.immediate) {
                        runCatching { Search.filter(vault, logins, query, filter, label = { Tags.label(this@AutofillActivity, it) }) }
                            .onSuccess { list ->
                                val found = if (query.isNotBlank()) list else matches.filter { it in list } + list.filter { it !in matches }
                                found.firstOrNull()?.let { onPick(it.id) }
                            }
                            .onFailure { report(it) }
                    }
                },
                tag = "autofillSearch",
            )
            Text(
                stringResource(R.string.autofill_hold_hint),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp),
            )
            if (query.isBlank() && groups.isNotEmpty()) GroupPills(tabs, logins, groups, group, Modifier.padding(top = 12.dp))
            HorizontalPager(
                state = tabs.pager,
                userScrollEnabled = query.isBlank(),
                flingBehavior = rememberGroupFling(tabs.pager),
                key = { tabs.order.getOrElse(it) { "" } },
                verticalAlignment = Alignment.Top,
            ) { page ->
                val key = tabs.key(page)
                val narrowed = rememberSearch(
                    vault,
                    logins,
                    query,
                    if (query.isNotBlank()) GroupFilter.All else groupFilter(key),
                    label = { Tags.label(this@AutofillActivity, it) },
                    onError = { report(it) },
                )
                val found = if (query.isNotBlank()) narrowed else matches.filter { it in narrowed } + narrowed.filter { it !in matches }
                LazyColumn(Modifier.padding(top = 8.dp)) {
                    if (found.isEmpty()) {
                        item {
                            Text(
                                when {
                                    logins.isEmpty() -> stringResource(R.string.autofill_no_logins_yet)
                                    query.isNotBlank() -> stringResource(R.string.autofill_no_logins_match)
                                    else -> stringResource(R.string.autofill_no_logins_in_group)
                                },
                                color = Palette.muted,
                                style = MaterialTheme.typography.bodyMedium,
                                modifier = Modifier.padding(horizontal = 24.dp, vertical = 16.dp),
                            )
                        }
                    }
                    items(found, key = { it.id }) { HeldEntry(it, onPick) }
                }
            }
        }
    }

    private object Filled {
        private const val MEMORY_MILLIS = 15 * 60_000L
        private val filled = mutableMapOf<Pair<String, AutofillId>, Long>()

        @Synchronized
        fun again(entry: String, targets: List<AutofillId>): Boolean {
            val now = System.currentTimeMillis()
            filled.entries.removeAll { now - it.value > MEMORY_MILLIS }
            return targets.any { (entry to it) in filled }
        }

        @Synchronized
        fun note(entry: String, targets: List<AutofillId>) {
            val now = System.currentTimeMillis()
            targets.forEach { filled[entry to it] = now }
        }
    }

    companion object {
        private const val MODE = "mode"
        private const val ENTRY = "entry"
        private const val USERNAMES = "usernames"
        private const val PASSWORDS = "passwords"
        private const val CODES = "codes"
        private const val CARDS = "cards"
        private const val DOMAIN = "domain"
        private const val PACKAGE = "package"
        private const val SAVED_USERNAME = "username"
        private const val SAVED_PASSWORD = "password"
        private const val DIGITS = "digits"
        private const val VIA_APP = "viaApp"
        private const val CHANGING = "changing"
        private const val SIGNUP = "signup"
        private const val RESET = "reset"
        private const val SAVED_CURRENT = "current"
        private const val NETWORK = "network"
        private const val HIDDEN = "••••••••"
        private const val CODE_WAIT_MILLIS = 3 * 60_000L
        private const val CODE_POLL_MILLIS = 500L
        private val requests = AtomicInteger()

        private fun intent(context: Context, form: Form, mode: Mode, entry: String?) = Intent(context, AutofillActivity::class.java)
            .putExtra(MODE, mode.name)
            .putExtra(ENTRY, entry)
            .putParcelableArrayListExtra(USERNAMES, ArrayList(form.usernames))
            .putParcelableArrayListExtra(PASSWORDS, ArrayList(form.passwords))
            .putParcelableArrayListExtra(CODES, ArrayList(form.codes))
            .putParcelableArrayListExtra(CARDS, ArrayList(form.cards.map(CardField::bundle)))
            .putExtra(DOMAIN, form.target.domain)
            .putExtra(PACKAGE, form.target.packageName)
            .putExtra(VIA_APP, form.target.viaApp)
            .putExtra(DIGITS, form.digits)
            .putExtra(SIGNUP, form.signup)
            .putExtra(RESET, form.reset)
            .putExtra(SAVED_USERNAME, form.username)
            .putExtra(SAVED_CURRENT, form.current)

        fun confirmation(context: Context, form: Form, username: String?, password: String, changing: Boolean, signup: Boolean): Intent =
            Intent(context, AutofillActivity::class.java)
                .putExtra(MODE, Mode.Save.name)
                .putParcelableArrayListExtra(USERNAMES, ArrayList(form.usernames))
                .putExtra(DOMAIN, form.target.domain)
                .putExtra(PACKAGE, form.target.packageName)
                .putExtra(VIA_APP, form.target.viaApp)
                .putExtra(SAVED_USERNAME, username)
                .putExtra(SAVED_PASSWORD, password)
                .putExtra(SAVED_CURRENT, form.current)
                .putExtra(NETWORK, form.network)
                .putExtra(CHANGING, changing)
                .putExtra(SIGNUP, signup)
                .putExtra(RESET, form.reset)

        private fun pending(context: Context, intent: Intent): PendingIntent = PendingIntent.getActivity(
            context,
            requests.incrementAndGet(),
            intent,
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_CANCEL_CURRENT,
        )

        fun authenticated(
            context: Context,
            presentations: Presentations,
            form: Form,
            mode: Mode,
            entry: String?,
            shownOn: Form = form,
            id: String? = null,
            changing: Boolean = form.changing,
        ): Dataset {
            val builder = Dataset.Builder(presentations)
            if (id != null) builder.setId(id)
            shownOn.all.forEach { builder.setField(it, Field.Builder().setFilter(TesseraAutofillService.ANY).build()) }
            builder.setAuthentication(pending(context, intent(context, form, mode, entry).putExtra(CHANGING, changing)).intentSender)
            return builder.build()
        }

        fun saving(context: Context, form: Form): PendingIntent = pending(
            context,
            intent(context, form, Mode.Confirm, null)
                .putExtra(SAVED_USERNAME, form.username)
                .putExtra(SAVED_PASSWORD, form.password)
                .putExtra(SAVED_CURRENT, form.current)
                .putExtra(NETWORK, form.network)
                .putExtra(CHANGING, form.changing)
                .putExtra(RESET, form.reset),
        )
    }
}