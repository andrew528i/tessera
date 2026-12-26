package dev.panzer.tessera.autofill

import android.app.assist.AssistStructure
import android.text.InputType
import android.view.View
import android.view.autofill.AutofillId
import dev.panzer.tessera.data.Diagnostics
import uniffi.tessera.AutofillField
import uniffi.tessera.AutofillForm
import uniffi.tessera.AutofillKind
import uniffi.tessera.AutofillRole
import uniffi.tessera.AutofillScreen
import uniffi.tessera.AutofillVerdict
import uniffi.tessera.CheckoutSection
import uniffi.tessera.CheckoutPart
import uniffi.tessera.CheckoutPhone
import uniffi.tessera.checkoutDialCode
import uniffi.tessera.checkoutShape
import uniffi.tessera.checkoutSection
import uniffi.tessera.classifyCheckout
import uniffi.tessera.classifyForm

data class Form(
    val usernames: List<AutofillId>,
    val passwords: List<AutofillId>,
    val codes: List<AutofillId>,
    val target: Target,
    val username: String?,
    val password: String?,
    val digits: Boolean = false,
    val numeric: Boolean = false,
    val signup: Boolean = false,
    val reset: Boolean = false,
    val fresh: List<AutofillId> = emptyList(),
    val current: String? = null,
    val submit: AutofillId? = null,
    val hidden: List<AutofillId> = emptyList(),
    val network: String? = null,
    val focused: AutofillId? = null,
    val cards: List<CardField> = emptyList(),
    val webauthn: Boolean = false,
    val local: Boolean = false,
    val emailCode: Boolean = false,
    val steps: Int = 0,
    val screenMode: AutofillScreen = AutofillScreen.UNKNOWN,
    val unknown: Boolean = false,
) {
    val codeTargets: List<AutofillId> get() = codes.ifEmpty { if (usernames.isEmpty() && numeric) passwords else emptyList() }

    val changing: Boolean get() = fresh.isNotEmpty() && fresh.size < passwords.size

    val registration: Boolean get() = signup && !changing && !reset && usernames.isNotEmpty()

    val stored: List<AutofillId> get() = if (changing) passwords - fresh.toSet() else passwords

    val empty: Boolean get() = usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty() && cards.isEmpty()

    val all: Array<AutofillId> get() = (usernames + passwords + codes + cards.map { it.id }).toTypedArray()

    val forCards: Boolean get() = cards.isNotEmpty() && (cards.any { it.id == focused } || usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty())

    companion object {
        private const val WIFI_FORM = "l_wifidialog"
        private const val MAX_PHONE_HINTS = 12
        private const val WIFI_NAME = "ssid"
        private const val DIALOG_TITLE = "alertTitle"
        private const val PAGE_TITLE = "collapsing_toolbar"
        private const val MAX_SCREEN_TEXT = 4000
        private val CODED_ATTRIBUTES = setOf("type", "autocomplete", "inputmode", "maxlength", "name", "id")
        private val CODE = Regex("[A-Za-z0-9_.:\\[\\] -]{1,48}")
        private val DIGIT = Regex("[0-9]")

        fun peekTarget(structure: AssistStructure): Target? {
            var domain: String? = null
            fun visit(node: AssistStructure.ViewNode) {
                if (domain == null) node.webDomain?.takeIf { it.isNotBlank() }?.let { domain = it }
                if (domain != null) return
                for (index in 0 until node.childCount) visit(node.getChildAt(index))
            }
            for (index in 0 until structure.windowNodeCount) visit(structure.getWindowNodeAt(index).rootViewNode)
            val packageName = structure.activityComponent?.packageName
            return if (domain == null && packageName == null) null else Target(domain, packageName)
        }

        private val submitWords = Regex("""^(sign in|log ?in|log on|next|continue|submit|confirm|verify|sign up|register|create account|save|save changes|change|update|reset|войти|вход|далее|продолжить|подтвердить|зарегистрироваться|создать аккаунт|сохранить|отправить|изменить|сменить|обновить|сбросить)$""")

        fun parse(structure: AssistStructure, focusedId: AutofillId? = null, manual: Boolean = false, quiet: Boolean = false, previous: List<List<String>> = emptyList(), previousModes: List<AutofillScreen> = emptyList()): Form {
            val fields = mutableListOf<AssistStructure.ViewNode>()
            val buttons = mutableListOf<Pair<Int, AssistStructure.ViewNode>>()
            val checkout = mutableListOf<AssistStructure.ViewNode>()
            val checkoutFields = mutableListOf<AutofillField>()
            val sections = mutableListOf<CheckoutSection?>()
            val screenTexts = mutableListOf<String>()
            val buttonTexts = mutableListOf<String>()
            var domain: String? = null
            var focused: AssistStructure.ViewNode? = null
            var wifi = false
            var ssid: AssistStructure.ViewNode? = null
            var heading: String? = null
            var webauthn = false
            var section: CheckoutSection? = null
            val dialTexts = mutableListOf<String>()
            fun visit(node: AssistStructure.ViewNode, shown: Boolean) {
                val visible = shown && node.visibility == View.VISIBLE && (node.htmlInfo != null || node.width > 0 && node.height > 0) && !htmlHidden(node)
                when (node.idEntry) {
                    WIFI_FORM -> wifi = true
                    WIFI_NAME -> if (visible && node.autofillType == View.AUTOFILL_TYPE_TEXT) ssid = node
                    DIALOG_TITLE -> if (visible) heading = node.text?.toString()?.trim()?.takeIf(String::isNotEmpty)
                    PAGE_TITLE -> if (visible) heading = node.contentDescription?.toString()?.trim()?.takeIf(String::isNotEmpty)
                }
                if (domain == null) node.webDomain?.takeIf { it.isNotBlank() }?.let { domain = it }
                if (visible && !isInput(node)) {
                    node.text?.toString()?.trim()?.takeIf(String::isNotEmpty)?.let { text ->
                        checkoutSection(text)?.let { section = it }
                        if (checkoutDialCode(text) != null) dialTexts += text
                        if (screenTexts.sumOf { it.length } < MAX_SCREEN_TEXT) screenTexts += text
                        if (node.isClickable || node.className?.endsWith("Button") == true || node.htmlInfo?.tag.equals("button", true)) buttonTexts += text
                    }
                }
                if (visible && node.autofillId != null && (node.autofillType == View.AUTOFILL_TYPE_TEXT || node.autofillType == View.AUTOFILL_TYPE_LIST)) {
                    checkout += node
                    checkoutFields += neutral(node, false)
                    sections += section
                }
                if (visible && node.autofillId != null && node.autofillType == View.AUTOFILL_TYPE_TEXT) {
                    if (hints(node).any { it == "webauthn" } || "webauthn" in attributes(node)["autocomplete"].orEmpty().split(' ')) webauthn = true
                    fields += node
                    if (node.autofillId == focusedId || (focused == null && node.isFocused)) focused = node
                } else if (visible && node.autofillId != null && node.autofillType == View.AUTOFILL_TYPE_LIST) {
                    if (node.autofillId == focusedId || (focused == null && node.isFocused)) focused = node
                } else if (visible && node.autofillId != null && isSubmit(node)) {
                    buttons += fields.size to node
                }
                for (index in 0 until node.childCount) visit(node.getChildAt(index), visible)
            }
            for (index in 0 until structure.windowNodeCount) visit(structure.getWindowNodeAt(index).rootViewNode, true)
            fun value(nodes: List<AssistStructure.ViewNode>) =
                nodes.firstNotNullOfOrNull {
                    it.autofillValue?.takeIf { value -> value.isText }?.textValue?.toString()?.takeIf(String::isNotEmpty)
                        ?: it.text?.toString()?.takeIf(String::isNotEmpty)
                }
            val network = if (wifi) (if (ssid != null) value(listOf(ssid)) else heading).orEmpty() else null
            if (network != null) {
                fields.removeAll { it === ssid }
                if (!quiet) Diagnostics.log("autofill", "a Wi-Fi password form, network name ${if (network.isEmpty()) "missing" else "found"}")
            }
            val found = classifyCheckout(checkoutFields, sections).withIndex().mapNotNull { (index, part) -> part?.let { Triple(it, checkout[index], checkoutFields[index]) } }
            val cards = found.map { (part, node) -> part to node }
            val codeField = found.any { it.first == CheckoutPart.PHONE_CODE }
            val country = found.firstOrNull { it.first == CheckoutPart.COUNTRY && it.second.autofillType == View.AUTOFILL_TYPE_LIST }?.second?.let { node ->
                node.autofillValue?.takeIf { it.isList }?.listValue?.let { node.autofillOptions?.getOrNull(it)?.toString() }
            }
            fields.removeAll { node -> cards.any { it.second === node } }
            val screen = screenTexts.joinToString("\n")
            val buttonText = buttonTexts.joinToString(" ")
            val neutral = fields.map { node -> neutral(node, node === focused) }
            val verdict = classifyForm(AutofillForm(neutral, screen, buttonText, manual, previous.map { it.joinToString(",") }, previousModes, structure.activityComponent?.className.orEmpty()))
            if (!quiet) describe(structure.activityComponent?.flattenToShortString(), fields, verdict, cards, domain, focused, manual, screen.length, verdict.notes.joinToString("; "))
            val login = verdict.login?.let { fields[it.toInt()] }
            val usernames = verdict.usernames.map { fields[it.toInt()] }
            val passwords = verdict.passwords.map { fields[it.toInt()] }
            val codes = verdict.codes.map { fields[it.toInt()] }
            val fresh = verdict.fresh.map { fields[it.toInt()] }
            val lastField = verdict.roles.indices.lastOrNull { verdict.roles[it] == AutofillRole.PASSWORD || verdict.roles[it] == AutofillRole.USERNAME } ?: -1
            return Form(
                usernames = listOfNotNull(login?.autofillId),
                passwords = passwords.map { it.autofillId!! },
                codes = codes.map { it.autofillId!! },
                target = Target(domain, structure.activityComponent?.packageName),
                username = value(listOfNotNull(login) + usernames) ?: verdict.labelLogin,
                reset = verdict.reset,
                password = value(fresh) ?: value(passwords),
                digits = verdict.codeBoxes,
                numeric = passwords.isNotEmpty() && passwords.all { it.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_NUMBER },
                signup = verdict.signup,
                fresh = fresh.map { it.autofillId!! },
                current = value(passwords.filter { node -> fresh.none { it === node } }),
                submit = buttons.firstOrNull { it.first > lastField }?.second?.autofillId ?: buttons.lastOrNull()?.second?.autofillId,
                hidden = emptyList(),
                network = network,
                focused = focused?.autofillId,
                cards = found.map { (part, node, field) ->
                    val shape = checkoutShape(part, field)
                    CardField(
                        id = node.autofillId!!,
                        part = part,
                        layout = shape.layout,
                        joined = shape.joined,
                        options = node.autofillOptions?.map { it.toString() }.takeIf { node.autofillType == View.AUTOFILL_TYPE_LIST },
                        dial = value(listOf(node))?.takeIf { checkoutDialCode(it) != null },
                        keepDial = node.htmlInfo == null,
                        codeField = codeField,
                        phone = if (part == CheckoutPart.PHONE) phoneSignals(node, dialTexts, country) else null,
                    )
                },
                webauthn = webauthn,
                local = verdict.localPart,
                emailCode = verdict.emailCode,
                steps = verdict.steps.toInt(),
                screenMode = verdict.screen,
                unknown = verdict.unknown,
            )
        }

        private fun neutral(node: AssistStructure.ViewNode, focused: Boolean): AutofillField {
            val attributes = attributes(node)
            val inputType = node.inputType
            val inputClass = inputType and InputType.TYPE_MASK_CLASS
            val variation = inputType and InputType.TYPE_MASK_VARIATION
            val kind = when (inputClass) {
                InputType.TYPE_CLASS_TEXT -> AutofillKind.TEXT
                InputType.TYPE_CLASS_NUMBER -> AutofillKind.NUMBER
                InputType.TYPE_CLASS_PHONE -> AutofillKind.PHONE
                InputType.TYPE_CLASS_DATETIME -> AutofillKind.DATE_TIME
                InputType.TYPE_NULL -> AutofillKind.EMPTY
                else -> AutofillKind.OTHER
            }
            val masked = (inputClass == InputType.TYPE_CLASS_TEXT || inputClass == InputType.TYPE_NULL) && variation in setOf(
                InputType.TYPE_TEXT_VARIATION_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            )
            val multiline = node.htmlInfo?.tag.equals("textarea", true) ||
                inputClass == InputType.TYPE_CLASS_TEXT && inputType and (InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_IME_MULTI_LINE) != 0
            return AutofillField(
                key = node.autofillId?.toString().orEmpty(),
                idEntry = node.idEntry,
                hint = node.hint,
                label = node.contentDescription?.toString(),
                name = attributes["name"],
                htmlId = attributes["id"],
                placeholder = attributes["placeholder"],
                ariaLabel = attributes["aria-label"],
                htmlLabel = attributes["label"],
                title = attributes["title"],
                hints = node.autofillHints.orEmpty().filterNotNull().map { it.trim() },
                autocomplete = attributes["autocomplete"].orEmpty(),
                htmlType = attributes["type"].orEmpty(),
                inputmode = attributes["inputmode"].orEmpty(),
                kind = kind,
                masked = masked,
                numberPassword = inputClass == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD,
                personNameInput = inputClass == InputType.TYPE_CLASS_TEXT && variation == InputType.TYPE_TEXT_VARIATION_PERSON_NAME,
                maxLength = maxLength(node),
                visible = true,
                web = node.htmlInfo != null,
                multiline = multiline,
                decimal = inputClass == InputType.TYPE_CLASS_NUMBER && inputType and InputType.TYPE_NUMBER_FLAG_DECIMAL != 0 || attributes["inputmode"] == "decimal",
                focused = focused,
            )
        }

        private fun roleName(role: AutofillRole): String = when (role) {
            AutofillRole.USERNAME -> "Username"
            AutofillRole.PASSWORD -> "Password"
            AutofillRole.CODE -> "Code"
            AutofillRole.OTHER -> "Other"
        }

        private fun screenName(screen: AutofillScreen): String = when (screen) {
            AutofillScreen.SIGNUP -> "signup"
            AutofillScreen.SIGNIN -> "signin"
            AutofillScreen.UNKNOWN -> "unknown"
        }

        internal fun markup(tag: String, attributes: List<Pair<String, String?>>): String =
            tag + attributes.joinToString(prefix = "[", postfix = "]") { (name, value) -> if (name.lowercase() in CODED_ATTRIBUTES) "$name=${coded(value)}" else name }

        private fun coded(value: String?): String = when {
            value.isNullOrEmpty() -> ""
            CODE.matches(value) -> value.replace(DIGIT, "#")
            else -> "other"
        }

        private fun describe(
            activity: String?,
            fields: List<AssistStructure.ViewNode>,
            verdict: AutofillVerdict,
            cards: List<Pair<CheckoutPart, AssistStructure.ViewNode>>,
            domain: String?,
            focused: AssistStructure.ViewNode?,
            manual: Boolean,
            screen: Int,
            notes: String,
        ) {
            val described = fields.mapIndexed { index, node ->
                val html = node.htmlInfo?.let { info ->
                    markup(info.tag, info.attributes.orEmpty().map { it.first to it.second })
                }
                "  field role=${roleName(verdict.roles[index])} why=${verdict.reasons[index]} focused=${node === focused} id=${node.idEntry} class=${node.className} hints=${node.autofillHints?.joinToString { coded(it) }} " +
                    "inputType=0x${Integer.toHexString(node.inputType)} maxLength=${node.maxTextLength} hint=${node.hint?.length ?: 0} label=${node.contentDescription?.length ?: 0} filled=${node.autofillValue?.let { it.isText && it.textValue.isNotEmpty() } == true} html=$html"
            }.joinToString("\n")
            val cardLines = cards.joinToString("") { (part, node) -> "\n  card part=$part focused=${node === focused} id=${node.idEntry} hints=${node.autofillHints?.joinToString { coded(it) }} list=${node.autofillType == View.AUTOFILL_TYPE_LIST}" }
            Diagnostics.log(
                "autofill",
                "form activity=$activity domain=$domain manual=$manual fields=${fields.size} cards=${cards.size} hiddenLogins=0 ${screenName(verdict.screen)} steps=${verdict.steps} notes=$notes text=$screen\n$described$cardLines",
            )
        }

        private fun phoneSignals(node: AssistStructure.ViewNode, dialTexts: List<String>, country: String?): CheckoutPhone {
            val attributes = attributes(node)
            val marked = attributes.filterKeys { it.startsWith("data-") || it == "class" || it == "pattern" || it == "placeholder" || it == "title" || it == "aria-label" }
                .map { (name, value) -> if (name == "pattern" || name == "placeholder") value else "$name=$value" }
            val hints = (marked + listOfNotNull(node.hint, node.contentDescription?.toString()) + dialTexts).filter { it.isNotBlank() }.distinct().take(MAX_PHONE_HINTS)
            return CheckoutPhone(attributes["autocomplete"].orEmpty(), hints, maxLength(node), country)
        }

        private fun maxLength(node: AssistStructure.ViewNode): Int =
            node.maxTextLength.takeIf { it > 0 }
                ?: node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("maxlength", true) }?.second?.toIntOrNull()
                ?: -1

        private fun isInput(node: AssistStructure.ViewNode): Boolean {
            val tag = node.htmlInfo?.tag?.lowercase()
            if (tag == "input" || tag == "textarea" || tag == "select") return true
            return node.className.orEmpty().contains("EditText") || node.className.orEmpty().endsWith("AutoCompleteTextView")
        }

        private fun htmlHidden(node: AssistStructure.ViewNode): Boolean {
            val info = node.htmlInfo ?: return false
            val map = info.attributes.orEmpty().associate { it.first.lowercase() to (it.second ?: "").lowercase() }
            if (map["type"] == "hidden") return true
            if (map.containsKey("hidden")) return true
            if (map["aria-hidden"] == "true") return true
            val style = map["style"].orEmpty().replace(" ", "")
            return "display:none" in style || "visibility:hidden" in style
        }

        private fun isSubmit(node: AssistStructure.ViewNode): Boolean {
            val type = node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("type", true) }?.second?.lowercase()
            val button = node.className?.endsWith("Button") == true || node.htmlInfo?.tag.equals("button", true) || type == "submit"
            val text = (node.text?.toString() ?: node.contentDescription?.toString()).orEmpty().trim().lowercase()
            return (button || node.isClickable) && submitWords.matches(text)
        }

        private fun hints(node: AssistStructure.ViewNode): List<String> =
            node.autofillHints.orEmpty().mapNotNull { it?.trim()?.lowercase() }.filter { it.isNotEmpty() && it != "off" }

        private fun attributes(node: AssistStructure.ViewNode): Map<String, String> =
            node.htmlInfo?.attributes.orEmpty().associate { it.first.lowercase() to (it.second ?: "").lowercase() }
    }
}
