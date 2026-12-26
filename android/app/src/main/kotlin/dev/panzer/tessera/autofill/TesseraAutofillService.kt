package dev.panzer.tessera.autofill

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.app.slice.Slice
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BlendMode
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.Dataset
import android.service.autofill.Field
import android.service.autofill.FillCallback
import android.service.autofill.FillContext
import android.service.autofill.FillEventHistory
import android.service.autofill.FillRequest
import android.service.autofill.FillResponse
import android.service.autofill.InlinePresentation
import android.service.autofill.Presentations
import android.service.autofill.SaveCallback
import android.service.autofill.SaveInfo
import android.service.autofill.SaveRequest
import android.view.autofill.AutofillId
import android.view.autofill.AutofillValue
import android.widget.RemoteViews
import android.widget.inline.InlinePresentationSpec
import androidx.autofill.inline.UiVersions
import androidx.autofill.inline.v1.InlineSuggestionUi
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import dev.panzer.tessera.BuildConfig
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Vault
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.AppIcons
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Networks
import dev.panzer.tessera.data.PasswordService
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.SampleActivity
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.components.ago
import dev.panzer.tessera.ui.theme.Palette
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.SaveResult
import uniffi.tessera.SavedLogin
import uniffi.tessera.VerifiedHosts
import uniffi.tessera.Tag
import uniffi.tessera.TesseraException
import uniffi.tessera.maskedValue
import uniffi.tessera.splitCode

class TesseraAutofillService : AutofillService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    override fun onFillRequest(request: FillRequest, cancellation: CancellationSignal, callback: FillCallback) {
        val context = request.fillContexts.last()
        val component = context.structure.activityComponent
        if (component?.packageName == packageName) {
            callback.onSuccess(if (component.className == SampleActivity::class.java.name) sample(request, context) else null)
            return
        }
        forgetUsedCodes()
        val peek = Form.peekTarget(context.structure)?.let(::resolveTarget)
        val rawPrevious = request.fillContexts.dropLast(1).asReversed().mapNotNull { previousContext ->
            runCatching { Form.parse(previousContext.structure, quiet = true) }.getOrNull()
        }
        val previous = if (peek == null) rawPrevious else rawPrevious.filter { sameTarget(resolveTarget(it.target), peek) }
        val form = runCatching {
            trusted(
                Form.parse(
                    context.structure,
                    context.focusedId,
                    manual = request.flags and FillRequest.FLAG_MANUAL_REQUEST != 0,
                    previous = previous.map(::signature),
                    previousModes = previous.map { it.screenMode },
                ),
            )
        }.onFailure { Diagnostics.log("autofill", "could not read the form", it) }.getOrNull()
        if (form == null) {
            callback.onSuccess(null)
            return
        }
        if (Browsers.isBrowser(this, form.target.packageName) && form.target.domain != null) BrowserDomains.remember(form.target.packageName, form.target.domain)
        (form.username ?: previous.firstNotNullOfOrNull { it.username })?.let { name ->
            RecentLogins.remember(form.target, name)
            scope.launch {
                runCatching { TesseraApplication.of(this@TesseraAutofillService).vault.noteGeneratedUsername(form.target.domain, form.target.packageName, name) }
                    .onFailure { Diagnostics.log("autofill", "could not note the login of a generated password", it) }
                runCatching { nameSaved(form.target, name) }.onFailure { Diagnostics.log("autofill", "could not add the login to a saved sign-up", it) }
            }
        }
        if (form.empty) {
            callback.onSuccess(null)
            return
        }
        val job = scope.launch {
            val response = try {
                respond(form, request, previous)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Throwable) {
                Diagnostics.log("autofill", "could not answer the fill request", error)
                null
            }
            callback.onSuccess(response)
        }
        cancellation.setOnCancelListener { job.cancel() }
    }

    private suspend fun nameSaved(target: Target, name: String) {
        val saved = PendingGenerated.saved(target) ?: return
        val vault = TesseraApplication.of(this).vault
        val entry = vault.entries.value.firstOrNull { it.id == saved.entry && it.username.isNullOrEmpty() } ?: return
        if (looksLikeOneTimeCode(name) || !vault.isUnlockedFor(target)) return
        vault.update(entry.id, listOf(FieldValue(USERNAME, name.trim(), false)), entry.groupId)
        ConfirmedSaves.note(target, name, saved.password)
    }

    private fun sample(request: FillRequest, context: FillContext): FillResponse? {
        val form = runCatching { Form.parse(context.structure, context.focusedId, quiet = true) }.getOrNull() ?: return null
        val inline = Suggestions(this, request.inlineSuggestionsRequest?.inlinePresentationSpecs.orEmpty(), request.inlineSuggestionsRequest?.maxSuggestionCount ?: 0)
        val dataset = filled(inline.next(getString(R.string.sample_login), SampleActivity.EMAIL), form, SampleActivity.EMAIL, SampleActivity.PASSWORD, null) ?: return null
        return FillResponse.Builder().addDataset(dataset).build()
    }

    private fun signature(item: Form): List<String> = (item.usernames + item.passwords + item.codes).map { it.toString() }

    private fun trusted(form: Form): Form =
        if (form.target.domain != null && !Browsers.isBrowser(this, form.target.packageName)) form.copy(target = form.target.copy(viaApp = true)) else form

    override fun onSessionDestroyed(history: FillEventHistory?) {
        forgetUsed(history)
        val events = history?.events.orEmpty()
        val committed = events.any { it.type == FillEventHistory.Event.TYPE_CONTEXT_COMMITTED }
        val generated = events.filter {
            it.type == FillEventHistory.Event.TYPE_DATASET_SELECTED || it.type == FillEventHistory.Event.TYPE_DATASET_AUTHENTICATION_SELECTED
        }.any { it.datasetId == GENERATE_DATASET }
        val state = clientStateOf(history) ?: return
        val target = resolveTarget(Target(state.getString(STATE_DOMAIN), state.getString(STATE_PACKAGE)))
        if (events.any { it.type == FillEventHistory.Event.TYPE_SAVE_SHOWN }) {
            PendingGenerated.clear(target)
            return
        }
        if (!committed || !generated) return
        val pending = PendingGenerated.take(target) ?: return
        if (pending.savedInInbox) {
            Diagnostics.log("autofill", "the generated password was submitted, it is already kept in the inbox")
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                android.widget.Toast.makeText(this, R.string.autofill_sheet_locked, android.widget.Toast.LENGTH_SHORT).show()
            }
            return
        }
        if (ConfirmedSaves.any(target, pending.password)) return
        Diagnostics.log("autofill", "the generated password was submitted, showing the save confirmation")
        runCatching {
            startActivity(
                AutofillActivity.confirmation(this, pending.form, pending.username, pending.password, pending.changing, pending.signup)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }.onFailure { Diagnostics.log("autofill", "could not show the save confirmation after the submit", it) }
    }

    private fun forgetUsedCodes() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) return
        @Suppress("DEPRECATION")
        forgetUsed(runCatching { fillEventHistory }.getOrNull())
    }

    private fun rememberChosenCard(target: Target) {
        if (TesseraApplication.of(this).vault.isHidden()) return
        @Suppress("DEPRECATION")
        val history = runCatching { fillEventHistory }.getOrNull() ?: return
        val state = clientStateOf(history) ?: return
        if (!sameTarget(resolveTarget(Target(state.getString(STATE_DOMAIN), state.getString(STATE_PACKAGE))), resolveTarget(target))) return
        history.events.orEmpty()
            .filter { it.type == FillEventHistory.Event.TYPE_DATASET_SELECTED || it.type == FillEventHistory.Event.TYPE_DATASET_AUTHENTICATION_SELECTED }
            .mapNotNull { it.datasetId?.takeIf { id -> id.startsWith(CARD_DATASET) }?.removePrefix(CARD_DATASET) }
            .lastOrNull()
            ?.let { RecentCards.remember(target, it) }
    }

    private fun clientStateOf(history: FillEventHistory?): Bundle? {
        history?.clientState?.let { return it }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            history?.events?.lastOrNull { it.clientState != null }?.clientState?.let { return it }
        }
        return null
    }

    private fun forgetUsed(history: FillEventHistory?) {
        val chosen = history?.events.orEmpty()
            .filter { it.type == FillEventHistory.Event.TYPE_DATASET_SELECTED || it.type == FillEventHistory.Event.TYPE_DATASET_AUTHENTICATION_SELECTED }
            .mapNotNull { it.datasetId }
        chosen.filter { it.startsWith(SMS_DATASET) }.map { it.removePrefix(SMS_DATASET) }.forEach { code ->
            SmsCodes.markUsed(code)
            CodeNotifications.cancel(this, code)
        }
        val logins = chosen.filter { it.startsWith(ENTRY_DATASET) }.map { it.removePrefix(ENTRY_DATASET) }
        val cards = chosen.filter { it.startsWith(CARD_DATASET) }.map { it.removePrefix(CARD_DATASET) }
        (logins.map { it.substringBefore(ENTRY_SEPARATOR) } + cards).distinct().forEach(TesseraApplication.of(this).vault::markUsed)
        val state = clientStateOf(history)
        val target = state?.let { Target(it.getString(STATE_DOMAIN), it.getString(STATE_PACKAGE)) } ?: return
        if (chosen.isNotEmpty()) TesseraApplication.of(this).vault.touchSession(target)
        if (!TesseraApplication.of(this).vault.isHidden()) cards.lastOrNull()?.let { card -> RecentCards.remember(target, card) }
        logins.lastOrNull()?.let { login -> rememberLogin(TesseraApplication.of(this).vault, target, login) }
    }

    private suspend fun respond(found: Form, request: FillRequest, previous: List<Form>): FillResponse? {
        val inline = Suggestions(
            this,
            request.inlineSuggestionsRequest?.inlinePresentationSpecs.orEmpty(),
            request.inlineSuggestionsRequest?.maxSuggestionCount ?: 0,
            dropdown = request.flags and FillRequest.FLAG_MANUAL_REQUEST != 0,
        )
        if (found.forCards) return cards(found.copy(usernames = emptyList(), passwords = emptyList(), codes = emptyList()), inline)
        val form = found.copy(cards = emptyList())
        if (form.empty) return null
        val earlier = previous.firstNotNullOfOrNull { it.username }
        val app = TesseraApplication.of(this)
        val vault = app.vault
        val builder = FillResponse.Builder()
        builder.setFlags(FillResponse.FLAG_TRACK_CONTEXT_COMMITED)
        val codeTargets = form.codeTargets
        val offeredCodes = SmsCodes.offered(length = if (form.digits) form.codes.size else null).filter { !form.emailCode || it.app != null }
        val sms = offeredCodes.firstOrNull()
        val unlocked = vault.isUnlockedFor(form.target)
        Diagnostics.log(
            "autofill",
            "decided target=${form.target.domain ?: form.target.packageName} viaApp=${form.target.viaApp} usernames=${form.usernames.size} passwords=${form.passwords.size} " +
                "fresh=${form.fresh.size} codes=${form.codes.size} codeTargets=${codeTargets.size} digits=${form.digits} numeric=${form.numeric} " +
                "steps=${form.steps} earlier=${earlier != null} smsWaiting=${sms != null} locked=${!unlocked} " +
                "inline=${request.inlineSuggestionsRequest?.inlinePresentationSpecs?.size ?: 0}/${request.inlineSuggestionsRequest?.maxSuggestionCount ?: 0}",
        )
        val codeFields = form.copy(usernames = emptyList(), passwords = emptyList(), codes = codeTargets)
        if (codeTargets.isNotEmpty()) {
            offeredCodes.take(2).forEach { code ->
                val title = if (code.app != null) getString(R.string.code_chip, code.code) else getString(R.string.sms_code)
                val subtitle = if (code.app != null) {
                    getString(R.string.code_chip_from, code.app)
                } else {
                    resources.getQuantityString(R.plurals.autofill_sms_code_digits, code.code.length, code.code.length, code.sender)
                }
                filled(inline.next(title, subtitle), codeFields, null, null, code.code, id = SMS_DATASET + code.code)?.let(builder::addDataset)
            }
        }
        val generating = form.passwords.isNotEmpty() && !(form.usernames.isEmpty() && form.numeric)
        val newFields = form.copy(usernames = emptyList(), codes = emptyList(), passwords = form.fresh.ifEmpty { form.passwords })
        if (!unlocked) vault.lockedUse()
        val known = if (unlocked) vault.entries.value else withContext(Dispatchers.IO) { app.index.load() + app.locked.entries() }
        val matches = if (form.signup && !form.changing) emptyList() else candidates(known, form, earlier)
        val filling = form.copy(passwords = form.stored)
        val unknownOnly = form.unknown && matches.isEmpty()
        val generator = generating && (form.signup || unknownOnly)
        val strong = {
            AutofillActivity.authenticated(this, inline.next(getString(R.string.autofill_strong_password), getString(R.string.autofill_creates_and_saves)), newFields.copy(usernames = form.usernames), AutofillActivity.Mode.Generate, null, shownOn = newFields, id = GENERATE_DATASET, changing = form.changing)
        }
        val pick = {
            AutofillActivity.authenticated(this, inline.next("Tessera", getString(R.string.autofill_pick_another)), filling, AutofillActivity.Mode.Pick, null)
        }
        val pickFirst = unknownOnly && generator
        if (pickFirst) builder.addDataset(pick())
        if (generator) builder.addDataset(strong())
        Diagnostics.log(
            "autofill",
            "offered target=${form.target.domain ?: form.target.packageName} generator=$generator matches=${matches.size} recent=false local=${form.local} emailCode=${form.emailCode} changing=${form.changing}",
        )
        if (matches.isEmpty()) {
            if (form.signup) Diagnostics.log("autofill", "a new-password form, offering only a new password")
            else Diagnostics.log("autofill", "no login matched, offering the ways to create or pick one")
        }
        if (form.webauthn && PasswordService.passkeysOn(this) == false && Prompts.SERVICE !in app.settings.values.first().declined) {
            builder.addDataset(AutofillActivity.authenticated(this, inline.next(getString(R.string.autofill_passkeys_off), getString(R.string.autofill_passkeys_site)), filling, AutofillActivity.Mode.Passkeys, null))
        }
        matches.forEach { entry ->
            if (form.local && entry.username?.contains('@') == true) {
                Diagnostics.log("autofill", "not offering an entry on a username field with a fixed domain")
                return@forEach
            }
            val presentation = inline.next(entry.title, fills(entry, filling), icon = entryTile(this, entry.title, entry.urls))
            val id = ENTRY_DATASET + entry.id + if (vault.isHidden()) "" else ENTRY_SEPARATOR + entry.username.orEmpty()
            val covers = filling.usernames.any() && !entry.username.isNullOrEmpty() || filling.passwords.any() && entry.hasPassword || filling.codes.any() && entry.hasTotp
            if (!covers) {
                Diagnostics.log("autofill", "no dataset for an entry: it has nothing for fields usernames=${filling.usernames.size} passwords=${filling.passwords.size}")
                return@forEach
            }
            val dataset = if (!unlocked || vault.isHidden() || entry.hasTotp || form.changing) {
                AutofillActivity.authenticated(this, presentation, filling, AutofillActivity.Mode.Entry, entry.id, id = id)
            } else {
                runCatching {
                    val fields = vault.item(entry.id).fields.associate { it.name to it.value }
                    if (filling.usernames.any() && fields[USERNAME] != null || filling.passwords.any() && fields[PASSWORD] != null) {
                        filled(presentation, filling, fields[USERNAME], fields[PASSWORD], null, id = id)
                    } else {
                        null
                    }
                }.onFailure { Diagnostics.log("autofill", "could not offer an entry", it) }.getOrNull()
            }
            dataset?.let(builder::addDataset)
        }
        if (!pickFirst) builder.addDataset(pick())
        if (codeTargets.isNotEmpty() && offeredCodes.isEmpty() && BuildConfig.SMS && !form.emailCode) {
            builder.addDataset(AutofillActivity.authenticated(this, inline.next(getString(R.string.sms_code), getString(R.string.autofill_waiting_for_message), dimmed = true), codeFields, AutofillActivity.Mode.SmsCode, null))
        }
        saveInfo(form, matches, previous.flatMap { it.usernames + it.hidden }, generator)?.let(builder::setSaveInfo)
        builder.setClientState(Bundle().apply {
            putString(STATE_DOMAIN, form.target.domain)
            putString(STATE_PACKAGE, form.target.packageName)
        })
        return builder.build()
    }

    private suspend fun cards(form: Form, inline: Suggestions): FillResponse? {
        val app = TesseraApplication.of(this)
        val unlocked = app.vault.isUnlockedFor(form.target)
        Diagnostics.log("autofill", "decided card form fields=${form.cards.joinToString { it.part.name }} locked=${!unlocked}")
        val builder = FillResponse.Builder()
        builder.setFlags(FillResponse.FLAG_TRACK_CONTEXT_COMMITED)
        var offered = 0
        val known = if (unlocked) {
            app.vault.entries.value.filter { it.kind == Kind.CARD && it.trashed == null }.map { it to null }
        } else {
            withContext(Dispatchers.IO) { app.index.cards() }
        }
        rememberChosenCard(form.target)
        val again = RecentCards.recall(form.target)
        known.sortedWith(compareByDescending<Pair<uniffi.tessera.Entry, String?>> { it.first.id == again }.thenByDescending { it.first.used ?: 0uL }).forEach { (entry, ending) ->
            val title = if (entry.id == again) getString(R.string.autofill_fill_again, entry.title) else entry.title
            val id = CARD_DATASET + entry.id
            val dataset = if (unlocked) {
                runCatching {
                    val fields = app.vault.item(entry.id).fields.associate { it.name to it.value }
                    val shown = fields[CARD_NUMBER]?.let { maskedValue(CARD_NUMBER, it) } ?: getString(R.string.kind_card)
                    val presentation = inline.next(title, shown, icon = entryTile(this, entry.title, entry.urls))
                    if (app.vault.isHidden()) AutofillActivity.authenticated(this, presentation, form, AutofillActivity.Mode.Card, entry.id, id = id)
                    else card(presentation, form.cards, fields, id)
                }.onFailure { Diagnostics.log("autofill", "could not offer a card", it) }.getOrNull()
            } else {
                AutofillActivity.authenticated(this, inline.next(title, ending ?: getString(R.string.kind_card), icon = entryTile(this, entry.title, entry.urls)), form, AutofillActivity.Mode.Card, entry.id, id = id)
            }
            dataset?.let {
                builder.addDataset(it)
                offered++
            }
        }
        builder.setClientState(Bundle().apply {
            putString(STATE_DOMAIN, form.target.domain)
            putString(STATE_PACKAGE, form.target.packageName)
        })
        return if (offered > 0) builder.build() else null
    }

    private fun fills(entry: uniffi.tessera.Entry, form: Form): String {
        val lowercase = resources.getBoolean(R.bool.lowercase_field_names)
        val parts = listOfNotNull(
            R.string.field_username.takeIf { form.usernames.isNotEmpty() && entry.username != null },
            R.string.field_password.takeIf { form.passwords.isNotEmpty() && entry.hasPassword },
            R.string.item_one_time_code.takeIf { form.codes.isNotEmpty() && entry.hasTotp },
        ).mapIndexed { index, id ->
            val name = getString(id)
            if (index > 0 && lowercase && name.getOrNull(1)?.isUpperCase() != true) name.replaceFirstChar { it.lowercase() } else name
        }
        return listOfNotNull(entry.username, parts.joinToString(", ").ifEmpty { null }).joinToString(" · ").ifEmpty { "Tessera" }
    }

    private fun saveInfo(form: Form, matches: List<uniffi.tessera.Entry>, earlier: List<AutofillId>, generator: Boolean): SaveInfo? {
        if (form.passwords.isEmpty() && form.usernames.isNotEmpty() && form.codes.isEmpty() && form.network == null) {
            return SaveInfo.Builder(SaveInfo.SAVE_DATA_TYPE_USERNAME, form.usernames.toTypedArray())
                .setFlags(SaveInfo.FLAG_DELAY_SAVE)
                .build()
        }
        val password = (form.fresh.firstOrNull() ?: form.passwords.firstOrNull()) ?: return null
        if (form.usernames.isEmpty() && form.numeric) return null
        val value = form.password
        val nameless = PendingGenerated.saved(form.target)?.let { it.password == value && ConfirmedSaves.anonymous(form.target, it.password) } == true
        if (!value.isNullOrEmpty() && !nameless && ConfirmedSaves.any(form.target, value)) {
            Diagnostics.log("autofill", "save skipped: this login was saved a moment ago")
            return null
        }
        val logins = form.usernames.ifEmpty { if (form.signup) form.hidden + earlier else emptyList() }
        val optional = (logins + form.passwords.filter { it != password }).distinct()
        val types = if (logins.isEmpty()) SaveInfo.SAVE_DATA_TYPE_PASSWORD else SaveInfo.SAVE_DATA_TYPE_USERNAME or SaveInfo.SAVE_DATA_TYPE_PASSWORD
        val save = SaveInfo.Builder(types, arrayOf(password))
        val submit = form.submit
        if (submit != null) {
            save.setTriggerId(submit)
            save.setFlags(SaveInfo.FLAG_DONT_SAVE_ON_FINISH)
        } else if (generator && form.network == null && form.signup && form.fresh.isNotEmpty()) {
            save.setFlags(SaveInfo.FLAG_DONT_SAVE_ON_FINISH)
        } else {
            save.setFlags(SaveInfo.FLAG_SAVE_ON_ALL_VIEWS_INVISIBLE)
        }
        if (optional.isNotEmpty()) save.setOptionalIds(optional.toTypedArray())
        Diagnostics.log(
            "autofill",
            "save offered with login=${logins.isNotEmpty()} optional=${optional.size} changing=${form.changing} trigger=${submit != null} generator=$generator",
        )
        if (form.network != null) {
            save.setDescription(if (form.network.isEmpty()) getString(R.string.autofill_save_wifi) else getString(R.string.autofill_save_wifi_named, form.network))
        } else {
            val updating = matches.firstOrNull { Matcher.belongs(it, form.target) && form.changing }
            save.setDescription(updating?.let { getString(R.string.autofill_update_password_of, it.title) } ?: getString(R.string.autofill_save_login, Matcher.title(this, form.target)))
        }
        return save.build()
    }

    private fun candidates(entries: List<uniffi.tessera.Entry>, form: Form, earlier: String?): List<uniffi.tessera.Entry> {
        val cache = mutableMapOf<String, List<String>>()
        return Matcher.offered(entries, form.target, form.usernames.isEmpty() && form.passwords.isEmpty(), earlier, RecentLogins.recall(form.target), form.network) { pkg -> Matcher.verifiedHosts(this, pkg, cache) }.take(MAX_MATCHES)
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        forgetUsedCodes()
        TesseraApplication.of(this).vault.lockedUse()
        val forms = runCatching { request.fillContexts.map { trusted(Form.parse(it.structure, it.focusedId, quiet = true)) } }
            .onFailure { Diagnostics.log("autofill", "could not read the saved form", it) }
            .getOrNull()
        if (forms.isNullOrEmpty()) {
            callback.onSuccess()
            return
        }
        var last = forms.last()
        if (last.target.domain == null && Browsers.isBrowser(this, last.target.packageName)) {
            val domain = forms.asReversed().firstNotNullOfOrNull { it.target.domain } ?: BrowserDomains.recent(last.target.packageName)
            if (domain != null) last = last.copy(target = last.target.copy(domain = domain))
        }
        val related = forms.filter { sameTarget(resolveTarget(it.target), resolveTarget(last.target)) }
        val typed = related.asReversed().mapNotNull { form -> form.username?.trim()?.takeIf(String::isNotEmpty) }
            .firstOrNull { name -> !looksLikeOneTimeCode(name) }
        val form = last.copy(username = last.username ?: typed)
        form.username?.let { name -> RecentLogins.remember(form.target, name) }
        PendingGenerated.clear(resolveTarget(form.target))
        val password = form.password
        Diagnostics.log(
            "autofill",
            "save target=${form.target.domain ?: form.target.packageName} username=${form.username != null} changing=${form.changing} wifi=${form.network != null} " +
                "fresh=${form.fresh.size} passwords=${form.passwords.size} reset=${form.reset}",
        )
        if (password.isNullOrEmpty() || (form.network == null && looksLikeCode(password, form))) {
            Diagnostics.log("autofill", "nothing to save: ${if (password.isNullOrEmpty()) "no password" else "it looks like a one-time code"}")
            callback.onSuccess()
            return
        }
        if (ConfirmedSaves.any(form.target, password)) {
            if (form.username != null && ConfirmedSaves.anonymous(form.target, password)) {
                if (!TesseraApplication.of(this).vault.isUnlockedFor(form.target)) {
                    Diagnostics.log("autofill", "the login came after the confirmation, asking to unlock to add it")
                    callback.onSuccess(AutofillActivity.saving(this, form).intentSender)
                    return
                }
                scope.launch {
                    runCatching { save(this@TesseraAutofillService, form.target, form.username, password, form.current, form.network, form.registration, form.changing) }
                        .onSuccess {
                            Diagnostics.log("autofill", "added the login to the save confirmed a moment ago")
                            callback.onSuccess()
                        }
                        .onFailure {
                            Diagnostics.log("autofill", "could not add the login to the confirmed save", it)
                            callback.onSuccess()
                        }
                }
                return
            }
            Diagnostics.log("autofill", "already saved after the confirmation, not asking again")
            callback.onSuccess()
            return
        }
        Diagnostics.log("autofill", "showing the save confirmation")
        callback.onSuccess(AutofillActivity.saving(this, form).intentSender)
    }

    companion object {
        const val MAX_MATCHES = 4
        const val GENERATE_DATASET = "generate:strong"
        val ANY = java.util.regex.Pattern.compile("(?s).*")

        private const val SMS_DATASET = "sms:"
        private const val ENTRY_DATASET = "login:"
        private const val CARD_DATASET = "card:"
        private const val ENTRY_SEPARATOR = '|'
        private const val STATE_DOMAIN = "domain"
        private const val STATE_PACKAGE = "package"

        internal fun rememberLogin(vault: Vault, target: Target, login: String) {
            val id = login.substringBefore(ENTRY_SEPARATOR)
            val name = if (ENTRY_SEPARATOR in login) login.substringAfter(ENTRY_SEPARATOR) else (vault.entries.value.firstOrNull { it.id == id } ?: return).username
            RecentLogins.remember(target, name, id)
        }

        fun sameTarget(left: Target, right: Target): Boolean {
            if (left.domain != null && right.domain != null) return Matcher.base(left.domain.removePrefix("www.")) == Matcher.base(right.domain.removePrefix("www."))
            if (left.packageName != null && right.packageName != null) return left.packageName == right.packageName
            return false
        }

        fun resolveTarget(target: Target): Target {
            if (target.domain != null || target.packageName == null) return target
            val domain = BrowserDomains.recent(target.packageName) ?: return target
            return target.copy(domain = domain)
        }

        suspend fun verifiedFor(context: Context, target: Target): List<VerifiedHosts> {
            val vault = TesseraApplication.of(context).vault
            val packages = linkedSetOf<String>()
            target.packageName?.let(packages::add)
            vault.entries.value.forEach { entry ->
                entry.urls.forEach { url ->
                    url.trim().lowercase().takeIf { it.startsWith("androidapp://") }?.removePrefix("androidapp://")?.takeIf { it.isNotEmpty() }?.let(packages::add)
                }
            }
            val cache = mutableMapOf<String, List<String>>()
            return packages.mapNotNull { pkg ->
                val hosts = withContext(Dispatchers.IO) { Matcher.verifiedHosts(context, pkg, cache) }
                if (hosts.isEmpty()) null else VerifiedHosts(pkg, hosts)
            }
        }

        fun looksLikeCode(password: String, form: Form): Boolean =
            SmsCodes.isRecent(password) || (form.username == null && password.length in 4..8 && password.all(Char::isDigit))

        fun generated(presentations: Presentations, form: Form, username: String?, password: String, current: String?): Dataset? {
            val builder = Dataset.Builder(presentations)
            val fresh = form.fresh.ifEmpty { form.passwords }
            val placed = mutableSetOf<AutofillId>()
            var any = false
            fun put(ids: List<AutofillId>, value: String?) {
                if (value.isNullOrEmpty()) return
                ids.forEach {
                    builder.setField(it, Field.Builder().setValue(AutofillValue.forText(value)).setFilter(ANY).build())
                    placed += it
                    any = true
                }
            }
            put(fresh, password)
            put(form.usernames, username)
            val stored = form.passwords.filter { it !in fresh }
            put(stored, current)
            if (any) form.all.forEach { if (it !in placed) builder.setField(it, Field.Builder().setFilter(ANY).build()) }
            return if (any) builder.build() else null
        }

        fun filled(presentations: Presentations, form: Form, username: String?, password: String?, code: String?, id: String? = null): Dataset? {
            val builder = Dataset.Builder(presentations)
            if (id != null) builder.setId(id)
            val placed = mutableSetOf<AutofillId>()
            var any = false
            fun put(ids: List<AutofillId>, value: String?, secret: Boolean) {
                if (value.isNullOrEmpty()) return
                ids.forEach {
                    builder.setField(it, Field.Builder().setValue(AutofillValue.forText(value)).setFilter(ANY).build())
                    placed += it
                    any = true
                }
            }
            put(form.usernames, username, secret = false)
            put(form.passwords, password, secret = true)
            if (form.digits && code != null) {
                form.codes.zip(splitCode(code, form.codes.size.toUInt())).forEach { (id, digit) ->
                    builder.setField(id, Field.Builder().setValue(AutofillValue.forText(digit)).setFilter(ANY).build())
                    placed += id
                    any = true
                }
            } else {
                put(form.codes, code, secret = true)
            }
            if (any) form.all.forEach { if (it !in placed) builder.setField(it, Field.Builder().setFilter(ANY).build()) }
            return if (any) builder.build() else null
        }

        fun card(presentations: Presentations, cards: List<CardField>, fields: Map<String, String?>, id: String? = null): Dataset? {
            val builder = Dataset.Builder(presentations)
            if (id != null) builder.setId(id)
            var any = false
            val card = Cards.card(fields)
            cards.sortedByDescending { it.first }.forEach { field ->
                val value = if (field.options != null) Cards.option(field, card)?.let(AutofillValue::forList) else Cards.text(field, card)?.let(AutofillValue::forText)
                if (value != null) {
                    builder.setField(field.id, Field.Builder().setValue(value).setFilter(ANY).build())
                    any = true
                }
            }
            return if (any) builder.build() else null
        }

        suspend fun save(
            context: Context,
            target: Target,
            username: String?,
            password: String,
            current: String? = null,
            network: String? = null,
            signup: Boolean = false,
            changing: Boolean = false,
            picked: String? = null,
            asNew: Boolean = false,
            update: String? = null,
            group: String? = null,
        ): String {
            if (network != null) return savedMessage(context, saveNetwork(context, target, network, password))
            val saved = saveResult(context, target, username, password, current, network, signup, changing, picked, asNew, update, group)
            return savedMessage(context, saved)
        }

        suspend fun saveResult(
            context: Context,
            target: Target,
            username: String?,
            password: String,
            current: String? = null,
            network: String? = null,
            signup: Boolean = false,
            changing: Boolean = false,
            picked: String? = null,
            asNew: Boolean = false,
            update: String? = null,
            group: String? = null,
        ): SavedLogin {
            val vault = TesseraApplication.of(context).vault
            val name = username?.trim()?.takeIf { it.isNotEmpty() }
            val verified = verifiedFor(context, target)
            val plan = match(context, target, name, password, current, signup, changing, picked, asNew)
            Diagnostics.log(
                "autofill",
                "save matched=${plan.id != null} because ${plan.reason}, of ${plan.related} logins of this target, changing=$changing signup=$signup new=$asNew update=$update group=$group",
            )
            val title = Matcher.title(context, target)
            val saved = vault.saveLogin(target.domain, target.packageName, target.viaApp, title, name, password, current, signup && !changing, changing, picked, asNew, update, group, verified)
            ConfirmedSaves.note(target, name, password)
            return saved
        }

        fun savedMessage(context: Context, saved: SavedLogin): String = when (saved.result) {
            SaveResult.UPDATED_PASSWORD -> context.getString(R.string.autofill_updated_password, saved.title)
            SaveResult.ADDED_LOGIN -> context.getString(R.string.autofill_added_login, saved.title)
            SaveResult.ALREADY_HAS_PASSWORD -> context.getString(R.string.autofill_already_has_password, saved.title)
            SaveResult.CREATED -> context.getString(R.string.autofill_saved, saved.title)
        }

        suspend fun match(
            context: Context,
            target: Target,
            username: String?,
            password: String,
            current: String? = null,
            signup: Boolean = false,
            changing: Boolean = false,
            picked: String? = null,
            asNew: Boolean = false,
        ): MatchResult {
            val name = username?.trim()?.takeIf { it.isNotEmpty() }
            val title = Matcher.title(context, target)
            val found = TesseraApplication.of(context).vault.matchSave(
                target.domain,
                target.packageName,
                target.viaApp,
                title,
                name,
                password,
                current,
                signup,
                changing,
                picked,
                asNew,
                verifiedFor(context, target),
            )
            return MatchResult(found.existingId, found.existingTitle, found.reason, found.related.toInt(), found.choice)
        }

        suspend fun saveNetwork(context: Context, target: Target, network: String, password: String): SavedLogin {
            val vault = TesseraApplication.of(context).vault
            val title = if (network.isNotEmpty()) Networks.title(network)
            else Networks.unnamedTitle(vault.entries.value.filter { it.kind == Kind.LOGIN && it.username.isNullOrEmpty() }.map { it.title })
            val settings = Matcher.title(context, target)
            suspend fun passwordOf(entry: uniffi.tessera.Entry) = vault.item(entry.id).fields.firstOrNull { it.name == PASSWORD }?.value
            val networks = vault.entries.value.filter { Tag.WIFI in it.tags }
            val existing = networks.firstOrNull { Networks.matches(it, network) }
                ?: networks.firstOrNull { it.title.equals(title, ignoreCase = true) && (network.isNotEmpty() || passwordOf(it) == password) }
                ?: networks.firstOrNull { (Networks.isUnnamed(it.title) || it.title == settings) && it.username.isNullOrEmpty() && passwordOf(it) == password }
            ConfirmedSaves.note(target, null, password)
            if (existing == null) return create(context, target, title, network.ifEmpty { null }, password)
            val placeholder = Networks.isUnnamed(existing.title) || existing.title == settings
            val shown = if (placeholder && network.isNotEmpty()) title else existing.title
            val changes = listOfNotNull(
                FieldValue(PASSWORD, password, true).takeIf { passwordOf(existing) != password },
                FieldValue(USERNAME, network, false).takeIf { network.isNotEmpty() && existing.username != network },
                FieldValue(TITLE, shown, false).takeIf { shown != existing.title },
            )
            if (changes.isNotEmpty()) vault.update(existing.id, changes, existing.groupId)
            val result = when {
                changes.any { it.name == PASSWORD } -> SaveResult.UPDATED_PASSWORD
                changes.isNotEmpty() -> SaveResult.ADDED_LOGIN
                else -> SaveResult.ALREADY_HAS_PASSWORD
            }
            return SavedLogin(existing.id, shown, result)
        }

        private suspend fun create(context: Context, target: Target, title: String, username: String?, password: String, distinct: Boolean = false): SavedLogin {
            val vault = TesseraApplication.of(context).vault
            val url = Matcher.url(target)
            return try {
                val id = vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue(TITLE, title, false),
                        FieldValue(USERNAME, username, false),
                        FieldValue(PASSWORD, password, true),
                        FieldValue(URLS, url, false),
                    ),
                    null,
                )
                SavedLogin(id, title, SaveResult.CREATED)
            } catch (clash: TesseraException.Duplicate) {
                val existing = vault.item(clash.id)
                val place = target.domain?.removePrefix("www.") ?: target.packageName
                val ours = Matcher.belongs(existing.entry, target) || existing.entry.urls.none { it.isNotBlank() }
                val sameLogin = existing.entry.username.isNullOrEmpty() || username == null || existing.entry.username.equals(username, ignoreCase = true)
                val separate = "$title ($place)"
                if (place != null && title != separate && (distinct || !ours || !sameLogin)) {
                    Diagnostics.log("autofill", "the title clashed with ${if (ours) "another login" else "a login of another app or site"}, creating a separate entry")
                    return create(context, target, separate, username, password, distinct = true)
                }
                if (distinct || !ours || !sameLogin) throw clash
                val fields = existing.fields.associate { it.name to it.value }
                val urls = fields[URLS].orEmpty().lines().filter { it.isNotBlank() }
                val changes = listOfNotNull(
                    FieldValue(PASSWORD, password, true).takeIf { fields[PASSWORD] != password },
                    FieldValue(USERNAME, username, false).takeIf { existing.entry.username.isNullOrEmpty() && !username.isNullOrEmpty() },
                    FieldValue(URLS, (urls + url).joinToString("\n"), false).takeIf { url.isNotEmpty() && urls.none { it.trim().equals(url, ignoreCase = true) } },
                )
                if (changes.isNotEmpty()) vault.update(clash.id, changes, existing.entry.groupId)
                Diagnostics.log("autofill", "the new login matched an existing entry of the same app or site, updated it instead")
                val result = if (changes.any { it.name == PASSWORD }) SaveResult.UPDATED_PASSWORD else SaveResult.ALREADY_HAS_PASSWORD
                SavedLogin(clash.id, existing.entry.title, result)
            }
        }

    }
}

class Suggestions(private val context: Context, private val specs: List<InlinePresentationSpec>, private val limit: Int, private val dropdown: Boolean = false) {
    private var used = 0

    fun pinned(title: String, subtitle: String): Presentations = build(title, subtitle, pinned = true, dimmed = false, icon = null)

    fun next(title: String, subtitle: String, icon: Bitmap? = null, dimmed: Boolean = false): Presentations = build(title, subtitle, pinned = false, dimmed = dimmed, icon = icon)

    @SuppressLint("RestrictedApi")
    @Suppress("DEPRECATION")
    private fun build(title: String, subtitle: String, pinned: Boolean, dimmed: Boolean, icon: Bitmap?): Presentations {
        val menu = RemoteViews(context.packageName, R.layout.autofill_item).apply {
            setTextViewText(R.id.title, title)
            setTextViewText(R.id.subtitle, subtitle)
            if (icon != null) setImageViewBitmap(R.id.icon, icon) else setImageViewResource(R.id.icon, R.drawable.ic_autofill)
            if (dimmed) {
                setTextColor(R.id.title, DIMMED_TITLE)
                setTextColor(R.id.subtitle, DIMMED_SUBTITLE)
                setInt(R.id.icon, "setImageAlpha", DIMMED_ICON)
            }
        }
        val builder = Presentations.Builder().setMenuPresentation(menu).setDialogPresentation(menu)
        val spec = specs.getOrNull(used) ?: specs.lastOrNull()
        val room = pinned || used < maxOf(limit - 1, 1)
        if (!dropdown && spec != null && room && UiVersions.getVersions(spec.style).contains(UiVersions.INLINE_UI_VERSION_1)) {
            val attribution = PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            )
            val slice: Slice = InlineSuggestionUi.newContentBuilder(attribution)
                .setTitle(title)
                .setSubtitle(subtitle)
                .setStartIcon(if (icon != null) Icon.createWithBitmap(icon).setTintBlendMode(BlendMode.DST) else Icon.createWithResource(context, R.drawable.ic_autofill))
                .setContentDescription("$title, $subtitle")
                .build()
                .slice
            builder.setInlinePresentation(InlinePresentation(slice, spec, pinned))
        }
        used++
        return builder.build()
    }

    private companion object {
        const val DIMMED_TITLE = 0xFF6B7079.toInt()
        const val DIMMED_SUBTITLE = 0xFF5D626B.toInt()
        const val DIMMED_ICON = 110
    }
}

internal suspend fun entryTile(context: Context, title: String, urls: List<String>): Bitmap {
    val size = (28f * context.resources.displayMetrics.density).roundToInt().coerceAtLeast(64)
    val out = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val radius = size * 0.28f
    val shape = Path().apply { addRoundRect(RectF(0f, 0f, size.toFloat(), size.toFloat()), radius, radius, Path.Direction.CW) }
    val icon = runCatching { ownIcon(context, urls) }.getOrNull()
    if (icon != null) {
        val side = minOf(icon.width, icon.height)
        val left = (icon.width - side) / 2
        val top = (icon.height - side) / 2
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        canvas.save()
        canvas.clipPath(shape)
        canvas.drawColor(dev.panzer.tessera.ui.theme.LightColors.logoTile.toArgb())
        canvas.drawBitmap(icon, Rect(left, top, left + side, top + side), RectF(0f, 0f, size.toFloat(), size.toFloat()), paint)
        canvas.restore()
        canvas.drawPath(shape, Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = size * 0.018f
            color = dev.panzer.tessera.ui.theme.LightColors.logoBorder.toArgb()
        })
    } else {
        canvas.drawPath(shape, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Palette.tile(title).toArgb() })
        val letter = title.trim().firstOrNull()?.uppercase() ?: "?"
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Palette.letter.toArgb()
            textSize = size * 0.4f
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            textAlign = Paint.Align.CENTER
        }
        canvas.drawText(letter, size / 2f, size / 2f - (paint.descent() + paint.ascent()) / 2f, paint)
    }
    return out
}

private suspend fun ownIcon(context: Context, urls: List<String>): Bitmap? {
    for (raw in urls.sortedByDescending { it.trim().startsWith("androidapp://") }) {
        val url = raw.trim()
        if (url.startsWith("androidapp://")) {
            val packageName = url.removePrefix("androidapp://")
            AppIcons.icon(context, packageName)?.asAndroidBitmap()?.let { return it }
        } else if (url.isNotEmpty()) {
            WebsiteIcons.load(context, url, fetch = false)?.asAndroidBitmap()?.let { return it }
        }
    }
    return null
}