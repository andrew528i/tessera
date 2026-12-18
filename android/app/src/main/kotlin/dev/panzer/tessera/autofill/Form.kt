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
    val local: Boolean = false,
    val emailCode: Boolean = false,
    val focusedOther: AutofillId? = null,
) {
    val codeTargets: List<AutofillId> get() = codes.ifEmpty { if (usernames.isEmpty() && numeric) passwords else emptyList() }

    val changing: Boolean get() = fresh.isNotEmpty() && fresh.size < passwords.size

    val stored: List<AutofillId> get() = if (changing) passwords - fresh.toSet() else passwords

    val empty: Boolean get() = usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty() && cards.isEmpty()

    val all: Array<AutofillId> get() = (usernames + passwords + codes + listOfNotNull(focusedOther) + cards.map { it.id }).toTypedArray()

    val forCards: Boolean get() = cards.isNotEmpty() && (cards.any { it.id == focused } || usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty())

    companion object {
        private enum class Role { Username, Password, Code, Other }

        private enum class Screen { Signup, Signin, Unknown }

        private const val WIFI_FORM = "l_wifidialog"
        private const val WIFI_NAME = "ssid"
        private const val DIALOG_TITLE = "alertTitle"
        private const val PAGE_TITLE = "collapsing_toolbar"
        private const val MIN_BOXES = 4
        private const val MAX_BOXES = 8
        private const val MIN_CODE = 4
        private const val MAX_CODE = 8
        private const val MAX_SCREEN_TEXT = 4000

        private val personNames = setOf("name", "given-name", "family-name", "additional-name", "honorific-prefix", "honorific-suffix")
        private val codeWords = Regex("""(?<![a-z])(otp|totp|2fa|mfa|sms|code)(?![a-z])|one.?time|verification|two.?factor|authenticator|код|смс|одноразов|двухфактор|аутентификат""")
        private val camelCase = Regex("""(\p{Ll})(\p{Lu})""")
        private val otherCodes = Regex("""passkey|promo|coupon|voucher|gift|postal|zip|post.?code|country|area|referr|invite|cvc|cvv|csc|card|cc-|промо|купон|индекс|подар|приглаш|карт""")
        private val passwordWords = Regex("""passw|passcode|passphrase|пароль|парол|фраз[ауы]""")
        private val currentWords = Regex("""(?<![a-z])(current|old|existing|previous)(?![a-z])|текущ|стар|прежн""")
        private val newPasswordWords = Regex("""(?<![a-z])(new|create|choose|set|register|sign up|signup|confirm|repeat|retype|again)(?![a-z])|нов|придума|созда|выбер|выбор|регистр|повтор|подтверд|ещё раз|еще раз""")
        private val loginWords = Regex("""user|login|log.?in|sign.?in|identifier|e-?mail|account|логин|почт|имя пользователя""")
        private val emailOrLogin = Regex("""e-?mail|email|почт|user|login""")
        private val personNameWords = Regex("""(?<!account )(?<!user )(?<!login )(?<![a-z])name(?![a-z])|first ?name|last ?name|full ?name|given ?name|family ?name|surname|display name|им[яе]|фамили|отчеств""")
        private val dateWords = Regex("""birth|bday|birthday|date.?of.?birth|(?<![a-z])(dob|age|year|month|day)(?![a-z])|рождени|дата|возраст|(?<![а-яё])(год|года|месяц|день)(?![а-яё])""")
        private val phoneWords = Regex("""phone|mobile|(?<![a-z])tel(?![a-z])|телефон|моб|номер""")
        private val searchWords = Regex("""search|find|filter|query|поиск|найти|фильтр""")
        private val identifierWords = Regex("""(?<![a-z])(account|login|user|id|identifier|number)(?![a-z])|аккаунт|сч[её]т|идентификатор|логин""")
        private val localWords = Regex("""(?<![a-z])username(?![a-z])|user name|логин|имя пользователя|nickname|никнейм""")
        private val fixedDomain = Regex("""@|\b[a-z0-9-]+\.(com|net|org|me|io|ru|app|co|de|fr|es|it|pl|jp|br|uk|example|test|dev)\b""")
        private val emailWords = Regex("""e-?mail|почт|(?<![a-z])mail(?![a-z])|inbox""")
        private val smsWords = Regex("""(?<![a-z])(sms|text message)(?![a-z])|смс|сообщени""")
        private val signupScreen = Regex("""(?<![a-z])(sign up|signup|register|create (an? |your )?account|join|get started|new account|create (a )?password|set (a )?password)(?![a-z])|зарегистр|регистрац|созда(ть|йте) (аккаунт|учётную|учетную|пароль|профиль)|придума(йте|ть) пароль|inscri|créer un compte|registrarse|crear (una )?cuenta|crea (un )?account|crear (una )?contraseña|crea password|cadastr|criar (uma )?conta|criar senha|zarejestruj|utwórz (konto|hasło)|新規登録|アカウント作成|パスワードを作成""")
        private val signinScreen = Regex("""(?<![a-z])(sign in|log in|login|log on|welcome back|already have an account)(?![a-z])|войти|вход(?![а-яё])|введите пароль|anmelden|einloggen|iniciar sesión|connexion|se connecter|accedi|zaloguj|entrar|ログイン""")
        private val changeScreen = Regex("""change password|update password|reset password|forgot password|reset your password|сменить пароль|изменить пароль|сброс пароля|забыли пароль|новый пароль|восстановить пароль|passwort ändern|passwort zurücksetzen|cambiar contraseña|restablecer contraseña|modifier le mot de passe|réinitialiser|modificare la password|reimposta|zmień hasło|zresetuj hasło|alterar senha|redefinir senha|パスワードを変更|パスワードをリセット""")
        private val negatedCode = Regex("""\b(without|no)\s+(the\s+)?(country\s+)?code\b|\bcountry\s+code\b|без\s+кода""")
        private val submitWords = Regex("""^(sign in|log ?in|log on|next|continue|submit|confirm|verify|sign up|register|create account|save|войти|вход|далее|продолжить|подтвердить|зарегистрироваться|создать аккаунт|сохранить|отправить)$""")

        fun parse(structure: AssistStructure, focusedId: AutofillId? = null, manual: Boolean = false, quiet: Boolean = false): Form {
            val fields = mutableListOf<Pair<Role, AssistStructure.ViewNode>>()
            val hidden = mutableListOf<AssistStructure.ViewNode>()
            val buttons = mutableListOf<Pair<Int, AssistStructure.ViewNode>>()
            val hintedCards = mutableListOf<Pair<CardPart, AssistStructure.ViewNode>>()
            val wordedCards = mutableListOf<Pair<CardPart, AssistStructure.ViewNode>>()
            val screenTexts = mutableListOf<String>()
            val buttonTexts = mutableListOf<String>()
            var domain: String? = null
            var focused: AssistStructure.ViewNode? = null
            var wifi = false
            var ssid: AssistStructure.ViewNode? = null
            var heading: String? = null
            var webauthn = false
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
                        if (screenTexts.sumOf { it.length } < MAX_SCREEN_TEXT) screenTexts += text
                        if (node.isClickable || node.className?.endsWith("Button") == true || node.htmlInfo?.tag.equals("button", true)) buttonTexts += text
                    }
                }
                if (visible && node.autofillId != null && node.autofillType == View.AUTOFILL_TYPE_TEXT) {
                    Cards.hinted(hints(node), attributes(node)["autocomplete"].orEmpty())?.let { hintedCards += it to node }
                        ?: Cards.worded(words(node))?.let { wordedCards += it to node }
                    if (hints(node).any { it == "webauthn" } || "webauthn" in attributes(node)["autocomplete"].orEmpty().split(' ')) webauthn = true
                    fields += role(node) to node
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
                nodes.firstNotNullOfOrNull { it.autofillValue?.takeIf { value -> value.isText }?.textValue?.toString()?.takeIf(String::isNotEmpty) }
            val network = if (wifi) (if (ssid != null) value(listOf(ssid)) else heading).orEmpty() else null
            if (network != null) {
                fields.removeAll { it.second === ssid }
                hidden.clear()
                if (!quiet) Diagnostics.log("autofill", "a Wi-Fi password form, network name ${if (network.isEmpty()) "missing" else "found"}")
            }
            val cards = if (Cards.isCardForm(hintedCards.map { it.first }, wordedCards.map { it.first })) hintedCards + wordedCards else emptyList()
            fields.removeAll { field -> cards.any { it.second === field.second } }
            val screen = screenTexts.joinToString(" ").lowercase()
            val buttonText = buttonTexts.joinToString(" ").lowercase()
            val mode = when {
                signupScreen.containsMatchIn(screen) && !signinScreen.containsMatchIn(screen) -> Screen.Signup
                signinScreen.containsMatchIn(screen) && !signupScreen.containsMatchIn(screen) -> Screen.Signin
                signupScreen.containsMatchIn(screen) -> when {
                    signupScreen.containsMatchIn(buttonText) && !signinScreen.containsMatchIn(buttonText) -> Screen.Signup
                    signinScreen.containsMatchIn(buttonText) && !signupScreen.containsMatchIn(buttonText) -> Screen.Signin
                    else -> Screen.Unknown
                }
                else -> Screen.Unknown
            }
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
                fields.take(firstPassword).lastOrNull { it.first == Role.Other && plausibleLogin(it.second) }?.let { picked ->
                    usernames = listOf(picked)
                    fields.replaceAll { field -> if (field.second === picked.second) Role.Username to field.second else field }
                }
            }
            if (usernames.isEmpty() && passwords.isEmpty() && codes.isEmpty() && !wifi && !contact) {
                val candidates = fields.filter { it.first == Role.Other && plausibleLogin(it.second) }
                val pick = candidates.firstOrNull { it.second === focused } ?: candidates.firstOrNull()
                if (pick != null) {
                    usernames = listOf(pick)
                    fields.replaceAll { field -> if (field.second === pick.second) Role.Username to field.second else field }
                }
            }
            if (!quiet) describe(structure.activityComponent?.flattenToShortString(), fields, hidden, cards, domain, focused, manual, "${mode.name.lowercase()} screen=${screen.take(160)}")
            val login = usernames.firstOrNull { it.second === focused }
                ?: usernames.lastOrNull { firstPassword >= 0 && fields.indexOf(it) < firstPassword }
                ?: usernames.firstOrNull()
            val fresh = freshPasswords(passwords.map { it.second }, mode, changeScreen.containsMatchIn(screen))
            val lastField = fields.indexOfLast { it.first == Role.Password || it.first == Role.Username }
            val codeText = codes.joinToString(" ") { words(it.second) }
            val codeHintSms = codes.any { (_, node) -> hints(node).any { it.contains("sms") || it.contains("otp") } }
            val emailCode = codes.isNotEmpty() && when {
                emailWords.containsMatchIn(screen) && !smsWords.containsMatchIn(screen) -> true
                smsWords.containsMatchIn(screen) && !emailWords.containsMatchIn(screen) -> false
                emailWords.containsMatchIn(codeText) && !smsWords.containsMatchIn(codeText) && !codeHintSms -> true
                else -> false
            }
            val userWords = login?.second?.let { cleanWords(words(it)) }.orEmpty()
            val focusedOther = focused?.takeIf { node -> fields.any { it.second === node && it.first == Role.Other } && passwords.none { it.second === node } && codes.none { it.second === node } && login?.second !== node }?.autofillId
            val local = usernames.isNotEmpty() && passwords.isEmpty() && codes.isEmpty() &&
                (userWords.contains('@') || localWords.containsMatchIn(screen) && fixedDomain.containsMatchIn(screen) || localWords.containsMatchIn(userWords) && fixedDomain.containsMatchIn(screen))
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
                local = local,
                emailCode = emailCode,
                focusedOther = focusedOther,
            )
        }

        private fun freshPasswords(passwords: List<AssistStructure.ViewNode>, mode: Screen, change: Boolean): List<AssistStructure.ViewNode> {
            if (passwords.isEmpty()) return emptyList()
            val current = passwords.filter(::marksCurrent)
            if (current.isNotEmpty() && current.size < passwords.size) return passwords.filter { node -> current.none { it === node } }
            if (passwords.size >= 3) return passwords.drop(1)
            if (passwords.size == 2) return passwords
            val node = passwords[0]
            if (marksCurrent(node)) return emptyList()
            if (marksNewLabel(node)) return listOf(node)
            if (marksNewHint(node) && mode != Screen.Signin) return listOf(node)
            if (mode == Screen.Signup) return listOf(node)
            if (change && marksNewLabel(node)) return listOf(node)
            return emptyList()
        }

        private fun marksCurrent(node: AssistStructure.ViewNode): Boolean {
            val h = hints(node)
            val ac = attributes(node)["autocomplete"].orEmpty().split(' ').filter { it.isNotEmpty() }
            if (ac.any { it == "current-password" }) return true
            if (h.any { "currentpassword" in it || "current-password" in it }) return true
            return currentWords.containsMatchIn(cleanWords(words(node)))
        }

        private fun marksNewLabel(node: AssistStructure.ViewNode): Boolean {
            val w = cleanWords(words(node))
            return newPasswordWords.containsMatchIn(w) && !currentWords.containsMatchIn(w)
        }

        private fun marksNewHint(node: AssistStructure.ViewNode): Boolean {
            val h = hints(node)
            val ac = attributes(node)["autocomplete"].orEmpty().split(' ').filter { it.isNotEmpty() }
            if (ac.any { it == "new-password" }) return true
            return h.any { "newpassword" in it || "new-password" in it || "new-passwor" in it || "newpass" in it }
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
            screen: String,
        ) {
            val described = fields.joinToString("\n") { (role, node) ->
                val html = node.htmlInfo?.let { info ->
                    info.tag + info.attributes.orEmpty().filter { it.first.lowercase() != "value" }.joinToString(prefix = "[", postfix = "]") { "${it.first}=${it.second}" }
                }
                "  field role=$role focused=${node === focused} id=${node.idEntry} class=${node.className} hints=${node.autofillHints?.joinToString()} " +
                    "inputType=0x${Integer.toHexString(node.inputType)} maxLength=${node.maxTextLength} hint=${node.hint} label=${node.contentDescription} filled=${node.autofillValue?.let { it.isText && it.textValue.isNotEmpty() } == true} html=$html"
            }
            val cardLines = cards.joinToString("") { (part, node) -> "\n  card part=$part focused=${node === focused} id=${node.idEntry} hints=${node.autofillHints?.joinToString()} list=${node.autofillType == View.AUTOFILL_TYPE_LIST}" }
            Diagnostics.log("autofill", "form activity=$activity domain=$domain manual=$manual fields=${fields.size} cards=${cards.size} hiddenLogins=${hidden.size} $screen\n$described$cardLines")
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

        private fun isPassword(node: AssistStructure.ViewNode): Boolean {
            val variation = node.inputType and InputType.TYPE_MASK_VARIATION
            val type = attributes(node)["type"].orEmpty()
            if (type == "password") return true
            if (type == "text" || type == "email" || type == "tel") return false
            return variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        }

        private fun hints(node: AssistStructure.ViewNode): List<String> =
            node.autofillHints.orEmpty().mapNotNull { it?.trim()?.lowercase() }.filter { it.isNotEmpty() && it != "off" }

        private fun attributes(node: AssistStructure.ViewNode): Map<String, String> =
            node.htmlInfo?.attributes.orEmpty().associate { it.first.lowercase() to (it.second ?: "").lowercase() }

        private fun cleanWords(raw: String): String = raw.replace(negatedCode, " ")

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
                hints(node).any { it == View.AUTOFILL_HINT_NAME || it.startsWith("personname") || it.startsWith("persongiven") || it.startsWith("personfamily") } ||
                attributes(node)["autocomplete"].orEmpty().split(' ').any { it in personNames }
        }

        private fun plausibleLogin(node: AssistStructure.ViewNode): Boolean {
            val inputClass = node.inputType and InputType.TYPE_MASK_CLASS
            if (inputClass == InputType.TYPE_CLASS_PHONE || inputClass == InputType.TYPE_CLASS_NUMBER || inputClass == InputType.TYPE_CLASS_DATETIME) return false
            val attributes = attributes(node)
            val type = attributes["type"].orEmpty()
            if (type in setOf("tel", "date", "month", "week", "time", "number", "hidden", "search", "checkbox", "radio", "password")) return false
            if (attributes["inputmode"] == "numeric") return false
            val w = cleanWords(words(node))
            if (personName(node) || personNameWords.containsMatchIn(w) || dateWords.containsMatchIn(w) || searchWords.containsMatchIn(w)) return false
            if (phoneWords.containsMatchIn(w) && !loginWords.containsMatchIn(w)) return false
            if (otherCodes.containsMatchIn(w) || codeWords.containsMatchIn(w) || passwordWords.containsMatchIn(w)) return false
            return true
        }

        private fun role(node: AssistStructure.ViewNode): Role {
            val h = hints(node)
            val attributes = attributes(node)
            val autocomplete = attributes["autocomplete"].orEmpty()
            val ac = autocomplete.split(' ').filter { it.isNotEmpty() }
            val type = attributes["type"].orEmpty()
            val raw = cleanWords(words(node))
            val inputClass = node.inputType and InputType.TYPE_MASK_CLASS
            val variation = node.inputType and InputType.TYPE_MASK_VARIATION
            val numberClass = inputClass == InputType.TYPE_CLASS_NUMBER || attributes["inputmode"] == "numeric" || type == "number"
            val numberPassword = inputClass == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            val passwordVariation = (inputClass == InputType.TYPE_CLASS_TEXT || inputClass == InputType.TYPE_NULL) && variation in setOf(
                InputType.TYPE_TEXT_VARIATION_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            )
            val htmlPassword = type == "password"
            val phoneClass = inputClass == InputType.TYPE_CLASS_PHONE || type == "tel"
            val card = h.any { it.startsWith("creditcard") || it.startsWith("cc-") } || ac.any { it.startsWith("cc-") }
            val otp = ac.any { it == "one-time-code" } || h.any { it.contains("otp") || it.contains("one-time") || it.contains("2fa") || it.contains("sms") }
            val newHint = ac.any { it == "new-password" } || h.any { "newpassword" in it || "new-password" in it || "new-passwor" in it || "newpass" in it }
            val currentHint = ac.any { it == "current-password" } || h.any { "currentpassword" in it || "current-password" in it }
            val passwordHint = newHint || currentHint || h.any { "password" in it || "passcode" in it }
            val userHint = ac.any { it == "username" || it == "email" } || h.any { "user" in it || "email" in it || "login" in it }
            val phoneHint = ac.any { it == "tel" } || h.any { it.contains("phone") || it == "tel" }
            val nameHint = ac.any { it in personNames } || h.any { it == "name" || it.startsWith("personname") || it.startsWith("persongiven") || it.startsWith("personfamily") || "organization" in it }
            val dateHint = ac.any { it.startsWith("bday") } || h.any { "bday" in it || "birthday" in it || "birth" in it } || type in setOf("date", "month", "week", "time", "datetime-local")
            val searchHint = type == "search" || ac.any { it == "search" } || h.any { it.contains("search") }
            val codeKeyword = codeWords.containsMatchIn(raw)
            val passwordKeyword = passwordWords.containsMatchIn(raw)
            val loginKeyword = loginWords.containsMatchIn(raw) || userHint
            val identifierKeyword = identifierWords.containsMatchIn(raw) && !passwordKeyword
            return when {
                card -> Role.Other
                searchHint -> Role.Other
                dateHint -> Role.Other
                nameHint -> Role.Other
                otp -> Role.Code
                htmlPassword || passwordVariation || numberPassword -> when {
                    numberPassword && maxLength(node) in MIN_CODE..MAX_CODE && !currentHint && !newHint -> Role.Code
                    type == "text" && loginKeyword && !passwordKeyword -> Role.Username
                    identifierKeyword && !userHint -> Role.Username
                    else -> Role.Password
                }
                passwordHint -> when {
                    type == "text" && loginKeyword && !passwordKeyword -> Role.Username
                    identifierKeyword -> Role.Username
                    else -> Role.Password
                }
                ac.any { it == "username" || it == "email" } -> Role.Username
                userHint -> Role.Username
                phoneClass || phoneHint -> when {
                    emailOrLogin.containsMatchIn(raw) -> Role.Username
                    phoneWords.containsMatchIn(raw) -> Role.Other
                    codeKeyword -> Role.Code
                    else -> Role.Other
                }
                type == "email" -> Role.Username
                codeKeyword -> Role.Code
                passwordKeyword -> Role.Password
                personNameWords.containsMatchIn(raw) -> Role.Other
                dateWords.containsMatchIn(raw) -> Role.Other
                otherCodes.containsMatchIn(raw) -> Role.Other
                loginKeyword -> Role.Username
                phoneWords.containsMatchIn(raw) -> Role.Other
                numberClass && maxLength(node) in MIN_CODE..MAX_CODE -> Role.Code
                else -> Role.Other
            }
        }
    }
}