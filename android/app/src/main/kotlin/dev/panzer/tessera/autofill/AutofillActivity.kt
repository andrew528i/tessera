package dev.panzer.tessera.autofill

import android.app.PendingIntent
import android.app.assist.AssistStructure
import android.content.Context
import android.content.Intent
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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Diagnostics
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
import dev.panzer.tessera.ui.components.EntryChoice
import dev.panzer.tessera.ui.components.GroupPills
import dev.panzer.tessera.ui.components.HoldChoice
import dev.panzer.tessera.ui.components.HoldMenu
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.SecondsLeft
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.groupFilter
import dev.panzer.tessera.ui.components.rememberGroupTabs
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.tessera.Entry
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.maskedValue

class AutofillActivity : SheetActivity() {
    enum class Mode { Pick, Entry, Save, Generate, SmsCode, Recent, Card, Passkeys }

    private enum class Part { Username, Password, Code }

    private class Choice(val part: Part, val label: String, val shown: String, val value: String, val expiresAt: Long? = null, val period: Long = 30)

    private class Held(val entry: Entry, val choices: List<Choice>)

    private lateinit var form: Form
    private lateinit var mode: Mode

    override val heading: String get() = when (mode) {
        Mode.Save -> form.network?.let { if (it.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, it) } ?: getString(R.string.autofill_save_login, Matcher.title(this, form.target))
        Mode.SmsCode -> getString(R.string.sms_code)
        Mode.Passkeys -> getString(R.string.autofill_passkeys_off)
        else -> getString(R.string.autofill_fill, Matcher.title(this, form.target))
    }

    override val needsUnlock: Boolean get() = mode != Mode.SmsCode && mode != Mode.Passkeys

    private var generated by mutableStateOf("")
    private var login by mutableStateOf("")
    private var changing = false
    private var updates by mutableStateOf<List<uniffi.tessera.Entry>>(emptyList())
    private var updating by mutableStateOf<String?>(null)
    private var decided by mutableStateOf(false)
    private var asking by mutableStateOf<Held?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        mode = Mode.valueOf(intent.getStringExtra(MODE) ?: Mode.Pick.name)
        changing = intent.getBooleanExtra(CHANGING, false)
        val live = live()
        form = Form(
            usernames = ids(USERNAMES),
            passwords = ids(PASSWORDS),
            codes = ids(CODES),
            target = Target(intent.getStringExtra(DOMAIN), intent.getStringExtra(PACKAGE), intent.getBooleanExtra(VIA_APP, false)),
            username = live?.username ?: intent.getStringExtra(SAVED_USERNAME),
            password = intent.getStringExtra(SAVED_PASSWORD),
            digits = intent.getBooleanExtra(DIGITS, false),
            current = intent.getStringExtra(SAVED_CURRENT),
            network = intent.getStringExtra(NETWORK),
            focused = live?.focused,
            cards = intent.getParcelableArrayListExtra(CARDS, Bundle::class.java).orEmpty().mapNotNull(CardField::from),
        )
        super.onCreate(savedInstanceState)
    }

    private fun live(): Form? = runCatching {
        intent.getParcelableExtra(AutofillManager.EXTRA_ASSIST_STRUCTURE, AssistStructure::class.java)?.let { Form.parse(it, quiet = true) }
    }.onFailure { Diagnostics.log("autofill", "could not read the form at authentication", it) }.getOrNull()

    private fun deliver(dataset: Dataset) {
        val result = Intent()
            .putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, dataset)
            .putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT_EPHEMERAL_DATASET, true)
        setResult(RESULT_OK, result)
    }

    private fun ids(key: String): List<AutofillId> = intent.getParcelableArrayListExtra(key, AutofillId::class.java).orEmpty()

    override fun proceed() {
        when (mode) {
            Mode.Entry -> intent.getStringExtra(ENTRY)?.let { id -> fill(id) } ?: finish()
            Mode.Save -> save()
            Mode.Pick -> step = Step.Content
            Mode.Generate -> lifecycleScope.launch(Dispatchers.Main.immediate) {
                val vault = TesseraApplication.of(this@AutofillActivity).vault
                generated = vault.generateForSignup()
                login = form.username.orEmpty()
                if (changing) {
                    updates = Matcher.rank(vault.entries.value, form.target)
                    updating = updates.singleOrNull()?.id
                    decided = updates.size <= 1
                }
                step = Step.Content
            }
            Mode.SmsCode -> waitForCode()
            Mode.Recent -> intent.getStringExtra(ENTRY)?.let { id -> recent(id) } ?: finish()
            Mode.Card -> intent.getStringExtra(ENTRY)?.let { id -> fillCard(id) } ?: finish()
            Mode.Passkeys -> step = Step.Content
        }
    }

    @Composable
    override fun Content() = when (mode) {
        Mode.Generate -> Generator()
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
            val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(getString(R.string.sms_code), code.sender)
            TesseraAutofillService.filled(presentations, form, null, null, code.code)?.let { dataset ->
                deliver(dataset)
            }
            finish()
        }
    }

    @Composable
    private fun Option(title: String, subtitle: String, selected: Boolean, tag: String, onClick: () -> Unit) {
        Row(
            Modifier
                .fillMaxWidth()
                .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
                .padding(vertical = 8.dp)
                .testTag(tag),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = selected, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Palette.accent))
            Spacer(Modifier.width(12.dp))
            Column {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text)
                Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
            }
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
                deliver(dataset)
            }
            finish()
        }
    }

    private fun link(id: String) {
        val packageName = form.target.packageName?.takeIf { form.target.domain == null } ?: return
        val vault = TesseraApplication.of(this).vault
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val urls = vault.item(id).fields.firstOrNull { it.name == URLS }?.value.orEmpty()
                val address = "androidapp://$packageName"
                if (urls.lines().none { it.trim().equals(address, ignoreCase = true) }) {
                    val entry = vault.entries.value.firstOrNull { it.id == id } ?: return@runCatching
                    vault.update(id, listOf(FieldValue(URLS, (urls.lines().filter { it.isNotBlank() } + address).joinToString("\n"), false)), entry.groupId)
                    Diagnostics.log("autofill", "linked $packageName to ${entry.title}")
                }
            }.onFailure { Diagnostics.log("autofill", "could not link $packageName", it) }
        }
    }

    @Composable
    private fun Generator() {
        val app = TesseraApplication.of(this)
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text(stringResource(R.string.autofill_strong_password_for, Matcher.title(this@AutofillActivity, form.target)), style = MaterialTheme.typography.titleLarge, color = Palette.text)
            Text(
                generated,
                style = MaterialTheme.typography.titleMedium,
                fontFamily = Mono,
                color = Palette.text,
                modifier = Modifier.fillMaxWidth().background(Palette.raised, MaterialTheme.shapes.small).padding(16.dp).testTag("generatedPassword"),
            )
            if (changing && updates.isNotEmpty()) {
                Text(stringResource(R.string.autofill_which_login), style = MaterialTheme.typography.labelLarge, color = Palette.muted)
                Column(Modifier.heightIn(max = 220.dp).verticalScroll(rememberScrollState())) {
                    updates.forEach { entry ->
                        Option(entry.title, entry.username ?: stringResource(R.string.autofill_no_login), decided && updating == entry.id, "update:${entry.title}") {
                            updating = entry.id
                            decided = true
                        }
                    }
                    Option(stringResource(R.string.autofill_new_login), stringResource(R.string.autofill_keep_old), decided && updating == null, "update:new") {
                        updating = null
                        decided = true
                    }
                }
            }
            if (!changing || (decided && updating == null)) {
                TesseraTextField(
                    value = login,
                    onValueChange = { login = it },
                    label = stringResource(R.string.autofill_login_label),
                    keyboardType = KeyboardType.Email,
                    imeAction = ImeAction.Done,
                    onDone = { if (generated.isNotEmpty()) usePassword(generated) },
                    tag = "generatedLogin",
                )
                if (form.usernames.isNotEmpty() && login.isEmpty()) {
                    Text(stringResource(R.string.autofill_already_typed), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                }
            }
            Text(
                stringResource(R.string.autofill_saved_right_away),
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.muted,
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                QuietButton(stringResource(R.string.autofill_another_password), onClick = {
                    lifecycleScope.launch(Dispatchers.Main.immediate) { generated = app.vault.generateForSignup() }
                }, tag = "anotherPassword")
            }
            PrimaryButton(text = stringResource(R.string.autofill_use_password), onClick = { usePassword(generated) }, enabled = generated.isNotEmpty() && (!changing || decided), tag = "usePassword")
        }
    }

    private fun usePassword(password: String) {
        step = Step.Working
        val target = updates.firstOrNull { it.id == updating }.takeIf { changing }
        val name = target?.username ?: login.trim().ifEmpty { null }
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            val app = TesseraApplication.of(this@AutofillActivity)
            runCatching { app.vault.keepGenerated(password, form.target.domain, form.target.packageName, name) }
                .onFailure { Diagnostics.log("autofill", "could not keep the generated password in the history", it) }
            runCatching {
                if (target != null) {
                    app.vault.update(target.id, listOf(FieldValue(PASSWORD, password, true)), target.groupId)
                } else {
                    TesseraAutofillService.save(this@AutofillActivity, form.target, name, password)
                }
            }
                .onSuccess { Diagnostics.log("autofill", "saved the generated password for ${form.target.domain ?: form.target.packageName} username=${name != null}") }
                .onFailure { Diagnostics.log("autofill", "kept the generated password in the history only", it) }
            name?.let { RecentLogins.remember(form.target, it) }
            val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(getString(R.string.autofill_strong_password), "Tessera")
            TesseraAutofillService.filled(presentations, form.copy(codes = emptyList(), usernames = form.usernames.takeIf { name != null && !changing }.orEmpty()), name, password, null)?.let { dataset ->
                deliver(dataset)
            }
            finish()
        }
    }

    private fun save() {
        val password = form.password
        if (password.isNullOrEmpty()) {
            Diagnostics.log("autofill", "the save sheet got no password")
            finish()
            return
        }
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching { TesseraAutofillService.save(this@AutofillActivity, form.target, form.username, password, form.current, form.network) }
                .onSuccess {
                    Diagnostics.log("autofill", "saved after unlocking: $it")
                    Toast.makeText(this@AutofillActivity, it, Toast.LENGTH_SHORT).show()
                }
                .onFailure {
                    Diagnostics.log("autofill", "could not save after unlocking", it)
                    Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
                }
            setResult(RESULT_OK)
            finish()
        }
    }

    private fun fill(id: String) {
        val targets = form.usernames + form.passwords + form.codes
        if (Filled.again(id, targets)) {
            ask(id)
            return
        }
        val vault = TesseraApplication.of(this).vault
        step = Step.Working
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching {
                val item = vault.item(id)
                val fields = item.fields.associate { it.name to it.value }
                val code = if (item.entry.hasTotp) vault.totp(id).code else null
                if (code != null && form.codes.isEmpty()) copyCode(code)
                val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(item.entry.title, item.entry.username ?: "Tessera")
                RecentLogins.remember(form.target, item.entry.username, id)
                TesseraAutofillService.filled(presentations, form, fields[USERNAME], fields[PASSWORD], code)
            }.onSuccess { dataset ->
                if (dataset != null) {
                    vault.markUsed(id)
                    Filled.note(id, targets)
                    deliver(dataset)
                } else {
                    Toast.makeText(this@AutofillActivity, getString(R.string.autofill_nothing_to_fill), Toast.LENGTH_SHORT).show()
                }
            }.onFailure {
                Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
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
                val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(item.entry.title, fields[CARD_NUMBER]?.let { maskedValue(CARD_NUMBER, it) } ?: getString(R.string.kind_card))
                TesseraAutofillService.card(presentations, form.cards, fields)
            }.onSuccess { dataset ->
                if (dataset != null) {
                    vault.markUsed(id)
                    Diagnostics.log("autofill", "filled a card into ${form.cards.size} fields")
                    deliver(dataset)
                } else {
                    Toast.makeText(this@AutofillActivity, getString(R.string.autofill_nothing_to_fill), Toast.LENGTH_SHORT).show()
                }
            }.onFailure {
                Toast.makeText(this@AutofillActivity, describe(this@AutofillActivity, it), Toast.LENGTH_LONG).show()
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
                    val presentations = Suggestions(this@AutofillActivity, emptyList(), 0).next(entry.title, choice.label)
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
                found = runCatching { choices(entry) }.onFailure { Diagnostics.log("autofill", "could not list the fields of ${entry.title}", it) }.getOrDefault(emptyList())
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
        val matches = remember(logins) { Matcher.hinted(logins, form.target) }
        val tabs = rememberGroupTabs(groups, group) { group = it }
        fun shown(key: String): List<Entry> {
            if (query.isNotBlank()) return Search.filter(logins, query, GroupFilter.All, label = { Tags.label(this@AutofillActivity, it) })
            val inGroup = Search.filter(logins, "", groupFilter(key))
            return matches.filter { it in inGroup } + inGroup.filter { it !in matches }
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
                onDone = { shown(tabs.key(tabs.pager.currentPage)).firstOrNull()?.let { onPick(it.id) } },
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
                key = { tabs.order.getOrElse(it) { "" } },
                verticalAlignment = Alignment.Top,
            ) { page ->
                val found = shown(tabs.key(page))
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
            .putExtra(SAVED_USERNAME, form.username)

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
            shownOn.all.forEach { builder.setField(it, Field.Builder().build()) }
            builder.setAuthentication(pending(context, intent(context, form, mode, entry).putExtra(CHANGING, changing)).intentSender)
            return builder.build()
        }

        fun saving(context: Context, form: Form): PendingIntent = pending(
            context,
            intent(context, form, Mode.Save, null)
                .putExtra(SAVED_USERNAME, form.username)
                .putExtra(SAVED_PASSWORD, form.password)
                .putExtra(SAVED_CURRENT, form.current)
                .putExtra(NETWORK, form.network),
        )
    }
}
