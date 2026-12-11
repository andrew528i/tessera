package dev.panzer.tessera.autofill

import android.app.PendingIntent
import android.app.slice.Slice
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.Dataset
import android.service.autofill.Field
import android.service.autofill.FillCallback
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
import android.widget.Toast
import android.widget.inline.InlinePresentationSpec
import androidx.autofill.inline.UiVersions
import androidx.autofill.inline.v1.InlineSuggestionUi
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.SmsCodes
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.spacedCode
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

class TesseraAutofillService : AutofillService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    override fun onFillRequest(request: FillRequest, cancellation: CancellationSignal, callback: FillCallback) {
        forgetUsedCodes()
        val context = request.fillContexts.last()
        val form = Form.parse(context.structure, context.focusedId, manual = request.flags and FillRequest.FLAG_MANUAL_REQUEST != 0)
        if (form.empty || form.target.packageName == packageName) {
            callback.onSuccess(null)
            return
        }
        val job = scope.launch {
            val response = runCatching { respond(form, request) }
                .onFailure { Diagnostics.log("autofill", "could not answer the fill request", it) }
                .getOrNull()
            callback.onSuccess(response)
        }
        cancellation.setOnCancelListener { job.cancel() }
    }

    private fun forgetUsedCodes() {
        val events = runCatching { fillEventHistory?.events }.getOrNull().orEmpty()
        events
            .filter { it.type == FillEventHistory.Event.TYPE_DATASET_SELECTED || it.type == FillEventHistory.Event.TYPE_DATASET_AUTHENTICATION_SELECTED }
            .mapNotNull { event -> event.datasetId?.takeIf { it.startsWith(SMS_DATASET) }?.removePrefix(SMS_DATASET) }
            .forEach { code ->
                SmsCodes.markUsed(code)
                CodeNotifications.cancel(this, code)
            }
    }

    private suspend fun respond(form: Form, request: FillRequest): FillResponse {
        val vault = TesseraApplication.of(this).vault
        val inline = Suggestions(this, request.inlineSuggestionsRequest?.inlinePresentationSpecs.orEmpty(), request.inlineSuggestionsRequest?.maxSuggestionCount ?: 0)
        val builder = FillResponse.Builder()
        val codeTargets = form.codeTargets
        val sms = SmsCodes.latest()
        Diagnostics.log(
            "autofill",
            "decided target=${form.target.packageName ?: form.target.domain} usernames=${form.usernames.size} passwords=${form.passwords.size} " +
                "codes=${form.codes.size} codeTargets=${codeTargets.size} digits=${form.digits} numeric=${form.numeric} signup=${form.signup} " +
                "smsWaiting=${sms != null} locked=${vault.stage.value != Stage.Unlocked}",
        )
        if (codeTargets.isNotEmpty()) {
            sms?.let { sms ->
                val presentation = inline.next("Code from SMS", "${spacedCode(sms.code)} · ${sms.sender}")
                val target = form.copy(usernames = emptyList(), passwords = emptyList(), codes = codeTargets)
                filled(presentation, target, null, null, sms.code, id = SMS_DATASET + sms.code)?.let(builder::addDataset)
            }
        }
        val generating = form.passwords.isNotEmpty() && !(form.usernames.isEmpty() && form.numeric)
        val strong = { AutofillActivity.authenticated(this, inline.next("Strong password", "Tessera creates and keeps it"), form, AutofillActivity.Mode.Generate, null) }
        if (generating && form.signup) builder.addDataset(strong())
        val unlocked = vault.stage.value == Stage.Unlocked
        val known = if (unlocked) vault.entries.value else withContext(Dispatchers.IO) { TesseraApplication.of(this@TesseraAutofillService).index.load() }
        val matches = candidates(known, form)
        if (!unlocked) {
            matches.forEach { entry ->
                builder.addDataset(
                    AutofillActivity.authenticated(this, inline.next(entry.title, entry.username ?: "Tessera"), form, AutofillActivity.Mode.Entry, entry.id),
                )
            }
        }
        if (unlocked) {
            matches.forEach { entry ->
                if (entry.hasTotp) {
                    builder.addDataset(AutofillActivity.authenticated(this, inline.next(entry.title, entry.username ?: "Tessera"), form, AutofillActivity.Mode.Entry, entry.id))
                } else {
                    val fields = vault.item(entry.id).fields.associate { it.name to it.value }
                    if (form.usernames.any() && fields[USERNAME] != null || form.passwords.any() && fields[PASSWORD] != null) {
                        filled(inline.next(entry.title, entry.username ?: "Tessera"), form, fields[USERNAME], fields[PASSWORD], null)?.let(builder::addDataset)
                    }
                }
            }
        }
        if (generating && !form.signup && matches.isEmpty()) builder.addDataset(strong())
        builder.addDataset(AutofillActivity.authenticated(this, inline.next("Tessera", "Pick another login"), form, AutofillActivity.Mode.Pick, null))
        if (form.passwords.isNotEmpty() && !(form.usernames.isEmpty() && form.numeric)) {
            val save = SaveInfo.Builder(SaveInfo.SAVE_DATA_TYPE_USERNAME or SaveInfo.SAVE_DATA_TYPE_PASSWORD, form.passwords.toTypedArray())
                .setFlags(SaveInfo.FLAG_SAVE_ON_ALL_VIEWS_INVISIBLE)
            if (form.usernames.isNotEmpty()) save.setOptionalIds(form.usernames.toTypedArray())
            builder.setSaveInfo(save.build())
        }
        return builder.build()
    }

    private fun candidates(entries: List<uniffi.tessera.Entry>, form: Form): List<uniffi.tessera.Entry> {
        val codesOnly = form.usernames.isEmpty() && form.passwords.isEmpty()
        return Matcher.rank(entries, form.target).filter { !codesOnly || it.hasTotp }.take(MAX_MATCHES)
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        forgetUsedCodes()
        val forms = request.fillContexts.map { Form.parse(it.structure, it.focusedId) }
        val form = forms.last().copy(username = forms.last().username ?: forms.asReversed().firstNotNullOfOrNull { it.username })
        val password = form.password
        if (password.isNullOrEmpty() || looksLikeCode(password, form)) {
            callback.onSuccess()
            return
        }
        if (TesseraApplication.of(this).vault.stage.value != Stage.Unlocked) {
            callback.onSuccess(AutofillActivity.saving(this, form).intentSender)
            return
        }
        scope.launch {
            runCatching { save(this@TesseraAutofillService, form.target, form.username, password) }
                .onSuccess { message ->
                    callback.onSuccess()
                    Toast.makeText(this@TesseraAutofillService, message, Toast.LENGTH_SHORT).show()
                }
                .onFailure { callback.onFailure(describe(it)) }
        }
    }

    companion object {
        const val MAX_MATCHES = 4

        private const val SMS_DATASET = "sms:"

        fun looksLikeCode(password: String, form: Form): Boolean =
            SmsCodes.isRecent(password) || (form.username == null && password.length in 4..8 && password.all(Char::isDigit))

        fun filled(presentations: Presentations, form: Form, username: String?, password: String?, code: String?, id: String? = null): Dataset? {
            val builder = Dataset.Builder(presentations)
            if (id != null) builder.setId(id)
            var any = false
            fun put(ids: List<AutofillId>, value: String?) {
                if (value.isNullOrEmpty()) return
                ids.forEach {
                    builder.setField(it, Field.Builder().setValue(AutofillValue.forText(value)).build())
                    any = true
                }
            }
            put(form.usernames, username)
            put(form.passwords, password)
            if (form.digits && code != null) {
                form.codes.zip(code.toList()).forEach { (id, digit) ->
                    builder.setField(id, Field.Builder().setValue(AutofillValue.forText(digit.toString())).build())
                    any = true
                }
            } else {
                put(form.codes, code)
            }
            return if (any) builder.build() else null
        }

        suspend fun save(context: Context, target: Target, username: String?, password: String): String {
            val app = TesseraApplication.of(context)
            val vault = app.vault
            val name = username?.trim()?.takeIf { it.isNotEmpty() }
            val existing = name?.let { login -> Matcher.rank(vault.entries.value, target).firstOrNull { it.username == login } }
            val message = if (existing != null) {
                val current = vault.item(existing.id).fields.firstOrNull { it.name == PASSWORD }?.value
                if (current == password) {
                    "“${existing.title}” already has this password"
                } else {
                    vault.update(existing.id, listOf(FieldValue(PASSWORD, password, true)), existing.groupId)
                    "Updated the password of “${existing.title}”"
                }
            } else {
                vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue(TITLE, Matcher.title(target), false),
                        FieldValue(USERNAME, name, false),
                        FieldValue(PASSWORD, password, true),
                        FieldValue(URLS, Matcher.url(target), false),
                    ),
                    null,
                )
                "Saved “${Matcher.title(target)}” to Tessera"
            }
            app.generated.saved(password)
            return message
        }
    }
}

class Suggestions(private val context: Context, private val specs: List<InlinePresentationSpec>, private val limit: Int) {
    private var used = 0

    fun next(title: String, subtitle: String): Presentations {
        val menu = RemoteViews(context.packageName, R.layout.autofill_item).apply {
            setTextViewText(R.id.title, title)
            setTextViewText(R.id.subtitle, subtitle)
        }
        val builder = Presentations.Builder().setMenuPresentation(menu).setDialogPresentation(menu)
        val spec = specs.getOrNull(used) ?: specs.lastOrNull()
        if (spec != null && used < limit && UiVersions.getVersions(spec.style).contains(UiVersions.INLINE_UI_VERSION_1)) {
            val attribution = PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            )
            val slice: Slice = InlineSuggestionUi.newContentBuilder(attribution)
                .setTitle(title)
                .setSubtitle(subtitle)
                .setStartIcon(Icon.createWithResource(context, R.drawable.ic_autofill))
                .setContentDescription("$title, $subtitle")
                .build()
                .slice
            builder.setInlinePresentation(InlinePresentation(slice, spec, false))
        }
        used++
        return builder.build()
    }
}
