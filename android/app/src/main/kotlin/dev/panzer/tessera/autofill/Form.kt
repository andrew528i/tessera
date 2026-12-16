package dev.panzer.tessera.autofill

import android.app.assist.AssistStructure
import android.text.InputType
import android.view.View
import android.view.autofill.AutofillId
import dev.panzer.tessera.data.Diagnostics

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
    val fresh: List<AutofillId> = emptyList(),
    val current: String? = null,
    val submit: AutofillId? = null,
    val hidden: List<AutofillId> = emptyList(),
    val network: String? = null,
    val focused: AutofillId? = null,
    val cards: List<CardField> = emptyList(),
    val webauthn: Boolean = false,
) {
    val codeTargets: List<AutofillId> get() = codes.ifEmpty { if (usernames.isEmpty() && numeric) passwords else emptyList() }

    val changing: Boolean get() = fresh.isNotEmpty() && fresh.size < passwords.size

    val stored: List<AutofillId> get() = if (changing) passwords - fresh.toSet() else passwords

    val empty: Boolean get() = usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty() && cards.isEmpty()

    val all: Array<AutofillId> get() = (usernames + passwords + codes + cards.map { it.id }).toTypedArray()

    val forCards: Boolean get() = cards.isNotEmpty() && (cards.any { it.id == focused } || usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty())

    companion object {
        fun parse(structure: AssistStructure, focusedId: AutofillId? = null, manual: Boolean = false, quiet: Boolean = false): Form {
            val fields = mutableListOf<Pair<Role, AssistStructure.ViewNode>>()
            val hidden = mutableListOf<AssistStructure.ViewNode>()
            val buttons = mutableListOf<Pair<Int, AssistStructure.ViewNode>>()
            val hintedCards = mutableListOf<Pair<CardPart, AssistStructure.ViewNode>>()
            val wordedCards = mutableListOf<Pair<CardPart, AssistStructure.ViewNode>>()
            var domain: String? = null
            var focused: AssistStructure.ViewNode? = null
            var wifi = false
            var ssid: AssistStructure.ViewNode? = null
            var heading: String? = null
            var webauthn = false
            fun visit(node: AssistStructure.ViewNode, shown: Boolean) {
                val visible = shown && node.visibility == View.VISIBLE
                when (node.idEntry) {
                    WIFI_FORM -> wifi = true
                    WIFI_NAME -> if (visible && node.autofillType == View.AUTOFILL_TYPE_TEXT) ssid = node
                    DIALOG_TITLE -> if (visible) heading = node.text?.toString()?.trim()?.takeIf(String::isNotEmpty)
                    PAGE_TITLE -> if (visible) heading = node.contentDescription?.toString()?.trim()?.takeIf(String::isNotEmpty)
                }
                if (domain == null) node.webDomain?.takeIf { it.isNotBlank() }?.let { domain = it }
                if (visible && node.autofillId != null && (node.autofillType == View.AUTOFILL_TYPE_TEXT || node.autofillType == View.AUTOFILL_TYPE_LIST)) {
                    Cards.hinted(node.autofillHints.orEmpty().toList(), attributes(node)["autocomplete"].orEmpty())?.let { hintedCards += it to node }
                        ?: Cards.worded(words(node))?.let { wordedCards += it to node }
                    if (node.autofillType == View.AUTOFILL_TYPE_LIST && (node.autofillId == focusedId || (focused == null && node.isFocused))) focused = node
                }
                if (visible && node.autofillId != null && node.autofillType == View.AUTOFILL_TYPE_TEXT) {
                    if (node.autofillHints.orEmpty().any { it.trim().equals("webauthn", ignoreCase = true) } || "webauthn" in attributes(node)["autocomplete"].orEmpty().split(' ')) webauthn = true
                    fields += role(node) to node
                    if (node.autofillId == focusedId || (focused == null && node.isFocused)) focused = node
                } else if (node.autofillId != null && node.autofillType == View.AUTOFILL_TYPE_TEXT && role(node) == Role.Username) {
                    hidden += node
                } else if (visible && node.autofillId != null && isSubmit(node)) {
                    buttons += fields.size to node
                }
                for (index in 0 until node.childCount) visit(node.getChildAt(index), visible)
            }
            for (index in 0 until structure.windowNodeCount) visit(structure.getWindowNodeAt(index).rootViewNode, true)
            fun value(nodes: List<AssistStructure.ViewNode>) =
                nodes.firstNotNullOfOrNull { it.autofillValue?.takeIf { value -> value.isText }?.textValue?.toString()?.takeIf(String::isNotEmpty) }
            val network = if (wifi) (if (ssid != null) value(listOf(ssid)) else heading).orEmpty() else null
            if (network != null) {
                fields.removeAll { it.second === ssid }
                hidden.clear()
                if (!quiet) Diagnostics.log("autofill", "a Wi-Fi password form, network name ${if (network.isEmpty()) "missing" else "found"}")
            }
            val cards = if (Cards.isCardForm(hintedCards.map { it.first }, wordedCards.map { it.first })) hintedCards + wordedCards else emptyList()
            fields.removeAll { field -> cards.any { it.second === field.second } }
            if (!quiet) describe(structure.activityComponent?.flattenToShortString(), fields, hidden, cards, domain, focused, manual)
            if (manual) {
                focused?.takeIf { node -> fields.any { it.second === node && it.first == Role.Other } }?.let { node ->
                    val guess = when {
                        isPassword(node) -> Role.Password
                        node.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_NUMBER -> Role.Code
                        else -> Role.Username
                    }
                    fields.replaceAll { if (it.second === node) guess to node else it }
                }
            }
            val boxes = digitBoxes(fields)
            if (boxes.isNotEmpty()) fields.replaceAll { field -> if (boxes.any { it === field.second }) Role.Code to field.second else field }
            val passwords = fields.filter { it.first == Role.Password }
            val codes = fields.filter { it.first == Role.Code }
            val contact = passwords.isEmpty() && fields.any { it.first == Role.Other && personName(it.second) }
            var usernames = fields.filter { it.first == Role.Username && !wifi && !contact }
            val firstPassword = fields.indexOfFirst { it.first == Role.Password }
            if (usernames.isEmpty() && passwords.isNotEmpty() && !wifi) {
                fields.take(firstPassword).lastOrNull { it.first == Role.Other }?.let { usernames = listOf(it) }
            }
            val login = usernames.firstOrNull { it.second === focused }
                ?: usernames.lastOrNull { firstPassword >= 0 && fields.indexOf(it) < firstPassword }
                ?: usernames.firstOrNull()
            val fresh = freshPasswords(passwords.map { it.second })
            val lastField = fields.indexOfLast { it.first == Role.Password || it.first == Role.Username }
            return Form(
                usernames = listOfNotNull(login?.second?.autofillId),
                passwords = passwords.map { it.second.autofillId!! },
                codes = codes.map { it.second.autofillId!! },
                target = Target(domain, structure.activityComponent?.packageName),
                username = value(listOfNotNull(login?.second) + usernames.map { it.second }) ?: value(hidden.takeIf { usernames.isEmpty() }.orEmpty()),
                password = value(fresh) ?: value(passwords.map { it.second }),
                digits = codes.size >= MIN_BOXES && codes.all { maxLength(it.second) == 1 },
                numeric = passwords.isNotEmpty() && passwords.all { it.second.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_NUMBER },
                signup = fresh.isNotEmpty(),
                fresh = fresh.map { it.autofillId!! },
                current = value(passwords.map { it.second }.filter { node -> fresh.none { it === node } }),
                submit = buttons.firstOrNull { it.first > lastField }?.second?.autofillId ?: buttons.lastOrNull()?.second?.autofillId,
                hidden = if (usernames.isEmpty() && !contact) hidden.map { it.autofillId!! } else emptyList(),
                network = network,
                focused = focused?.autofillId,
                cards = cards.map { (part, node) ->
                    CardField(
                        id = node.autofillId!!,
                        part = part,
                        layout = Cards.layout(part, maxLength(node), words(node)),
                        joined = Cards.joined(part, maxLength(node)),
                        options = node.autofillOptions?.map { it.toString() }.takeIf { node.autofillType == View.AUTOFILL_TYPE_LIST },
                    )
                },
                webauthn = webauthn,
            )
        }

        private enum class Role { Username, Password, Code, Other }

        private const val WIFI_FORM = "l_wifidialog"
        private const val WIFI_NAME = "ssid"
        private const val DIALOG_TITLE = "alertTitle"
        private const val PAGE_TITLE = "collapsing_toolbar"
        private const val MIN_BOXES = 4
        private const val MAX_BOXES = 8
        private val codeWords = Regex("""(?<![a-z])(otp|totp|2fa|mfa|sms|code)(?![a-z])|one.?time|verification|two.?factor|authenticator|код|смс|одноразов|двухфактор|аутентификат""")
        private val camelCase = Regex("""(\p{Ll})(\p{Lu})""")
        private val otherCodes = Regex("""passkey|promo|coupon|voucher|gift|postal|zip|post.?code|country|area|referr|invite|cvc|cvv|csc|security.?code|card|cc-|промо|купон|индекс|подар|приглаш|карт""")
        private val passwordWords = Regex("""passw|passcode|пароль|парол""")
        private val currentWords = Regex("""(?<![a-z])(current|old|existing)(?![a-z])|текущ|стар|прежн""")
        private val newPasswordWords = Regex("""(?<![a-z])(new|create|choose|register|sign up|signup|confirm|repeat|retype|again)(?![a-z])|нов|придума|созда|регистр|повтор|ещё раз|еще раз""")
        private val submitWords = Regex("""^(sign in|log ?in|log on|next|continue|submit|confirm|verify|sign up|register|create account|save|войти|вход|далее|продолжить|подтвердить|зарегистрироваться|создать аккаунт|сохранить|отправить)$""")

        private fun freshPasswords(passwords: List<AssistStructure.ViewNode>): List<AssistStructure.ViewNode> {
            val marked = passwords.filter(::isNewPassword)
            val current = passwords.filter(::isCurrentPassword)
            return when {
                current.isNotEmpty() && current.size < passwords.size -> passwords.filter { node -> current.none { it === node } }
                passwords.size >= 3 -> passwords.drop(1)
                passwords.size == 2 -> passwords
                else -> marked
            }
        }

        private fun digitBoxes(fields: List<Pair<Role, AssistStructure.ViewNode>>): List<AssistStructure.ViewNode> {
            var best = emptyList<AssistStructure.ViewNode>()
            var run = mutableListOf<AssistStructure.ViewNode>()
            for ((role, node) in fields) {
                if (maxLength(node) == 1 && (role == Role.Other || role == Role.Code)) {
                    run += node
                } else {
                    run = mutableListOf()
                }
                if (run.size > best.size) best = run.toList()
            }
            return best.takeIf { it.size in MIN_BOXES..MAX_BOXES }.orEmpty()
        }

        private fun describe(
            activity: String?,
            fields: List<Pair<Role, AssistStructure.ViewNode>>,
            hidden: List<AssistStructure.ViewNode>,
            cards: List<Pair<CardPart, AssistStructure.ViewNode>>,
            domain: String?,
            focused: AssistStructure.ViewNode?,
            manual: Boolean,
        ) {
            val described = fields.joinToString("\n") { (role, node) ->
                val html = node.htmlInfo?.let { info ->
                    info.tag + info.attributes.orEmpty().filter { it.first.lowercase() != "value" }.joinToString(prefix = "[", postfix = "]") { "${it.first}=${it.second}" }
                }
                "  field role=$role focused=${node === focused} id=${node.idEntry} class=${node.className} hints=${node.autofillHints?.joinToString()} " +
                    "inputType=0x${Integer.toHexString(node.inputType)} maxLength=${node.maxTextLength} hint=${node.hint} label=${node.contentDescription} filled=${node.autofillValue?.let { it.isText && it.textValue.isNotEmpty() } == true} html=$html"
            }
            val cardLines = cards.joinToString("") { (part, node) -> "\n  card part=$part focused=${node === focused} id=${node.idEntry} hints=${node.autofillHints?.joinToString()} list=${node.autofillType == View.AUTOFILL_TYPE_LIST}" }
            Diagnostics.log("autofill", "form activity=$activity domain=$domain manual=$manual fields=${fields.size} cards=${cards.size} hiddenLogins=${hidden.size}\n$described$cardLines")
        }

        private fun maxLength(node: AssistStructure.ViewNode): Int =
            node.maxTextLength.takeIf { it > 0 }
                ?: node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("maxlength", true) }?.second?.toIntOrNull()
                ?: -1

        private fun isSubmit(node: AssistStructure.ViewNode): Boolean {
            val type = node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("type", true) }?.second?.lowercase()
            val button = node.className?.endsWith("Button") == true || node.htmlInfo?.tag.equals("button", true) || type == "submit"
            val text = (node.text?.toString() ?: node.contentDescription?.toString()).orEmpty().trim().lowercase()
            return (button || node.isClickable) && submitWords.matches(text)
        }

        private fun isPassword(node: AssistStructure.ViewNode): Boolean {
            val variation = node.inputType and InputType.TYPE_MASK_VARIATION
            val type = node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("type", true) }?.second
            return type.equals("password", true) || variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        }

        private fun isNewPassword(node: AssistStructure.ViewNode): Boolean {
            val hints = node.autofillHints.orEmpty().map { it.lowercase() }
            val autocomplete = node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("autocomplete", true) }?.second.orEmpty().lowercase()
            return hints.any { "newpassword" in it || "new-password" in it } || "new-password" in autocomplete || newPasswordWords.containsMatchIn(words(node))
        }

        private fun isCurrentPassword(node: AssistStructure.ViewNode): Boolean {
            val hints = node.autofillHints.orEmpty().map { it.lowercase() }
            val autocomplete = node.htmlInfo?.attributes.orEmpty().firstOrNull { it.first.equals("autocomplete", true) }?.second.orEmpty().lowercase()
            return hints.any { "currentpassword" in it || "current-password" in it } || "current-password" in autocomplete || currentWords.containsMatchIn(words(node))
        }

        private fun attributes(node: AssistStructure.ViewNode): Map<String, String> =
            node.htmlInfo?.attributes.orEmpty().associate { it.first.lowercase() to it.second.orEmpty().lowercase() }

        private fun words(node: AssistStructure.ViewNode): String {
            val attributes = attributes(node)
            return listOfNotNull(
                node.idEntry,
                node.hint,
                node.contentDescription?.toString(),
                attributes["name"],
                attributes["id"],
                attributes["placeholder"],
                attributes["aria-label"],
                attributes["label"],
                attributes["title"],
            )
                .joinToString(" ")
                .replace(camelCase, "$1 $2")
                .lowercase()
        }

        private fun personName(node: AssistStructure.ViewNode): Boolean {
            val textClass = node.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT
            return textClass && node.inputType and InputType.TYPE_MASK_VARIATION == InputType.TYPE_TEXT_VARIATION_PERSON_NAME ||
                node.autofillHints.orEmpty().any { it == View.AUTOFILL_HINT_NAME || it.startsWith("personName") } ||
                attributes(node)["autocomplete"].orEmpty().split(' ').any { it in personNames }
        }

        private fun role(node: AssistStructure.ViewNode): Role {
            val hints = node.autofillHints.orEmpty().map { it.lowercase() }
            val attributes = attributes(node)
            val autocomplete = attributes["autocomplete"].orEmpty()
            val type = attributes["type"].orEmpty()
            val words = words(node)
            val inputClass = node.inputType and InputType.TYPE_MASK_CLASS
            val variation = node.inputType and InputType.TYPE_MASK_VARIATION
            val textClass = inputClass == InputType.TYPE_CLASS_TEXT
            val numberClass = inputClass == InputType.TYPE_CLASS_NUMBER || attributes["inputmode"] == "numeric" || type == "number"
            val numberPassword = inputClass == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            val excluded = hints.any { it.startsWith("creditcard") || it.startsWith("cc-") } || autocomplete.startsWith("cc-") || otherCodes.containsMatchIn(words)
            return when {
                excluded -> Role.Other
                hints.any { "otp" in it || "one-time" in it || "2fa" in it || "sms" in it } ||
                    "one-time-code" in autocomplete ||
                    codeWords.containsMatchIn(words) -> Role.Code
                hints.any { "password" in it } || "password" in autocomplete || type == "password" || numberPassword ||
                    (textClass && variation in setOf(
                        InputType.TYPE_TEXT_VARIATION_PASSWORD,
                        InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
                        InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
                    )) -> Role.Password
                hints.any { "user" in it || "email" in it || "login" in it || "phone" in it } ||
                    autocomplete.split(' ').any { it in setOf("username", "email", "tel") } ||
                    type == "email" || type == "tel" ||
                    (textClass && variation in setOf(InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS)) ||
                    Regex("""user|login|log.?in|sign.?in|identifier|e-?mail|phone|account|nickname|логин|почт|телефон|имя пользователя""").containsMatchIn(words) -> Role.Username
                textClass && passwordWords.containsMatchIn(words) -> Role.Password
                numberClass && maxLength(node) in MIN_CODE..MAX_CODE -> Role.Code
                else -> Role.Other
            }
        }

        private val personNames = setOf("name", "given-name", "family-name", "additional-name", "honorific-prefix", "honorific-suffix")
        private const val MIN_CODE = 4
        private const val MAX_CODE = 8
    }
}
