package dev.panzer.tessera.autofill

import android.os.Bundle
import android.view.autofill.AutofillId
import dev.panzer.tessera.ui.CARD_CVV
import dev.panzer.tessera.ui.CARD_EXPIRY
import dev.panzer.tessera.ui.CARD_HOLDER
import dev.panzer.tessera.ui.CARD_NUMBER
import uniffi.tessera.CardExpiry
import uniffi.tessera.ExpiryLayout
import uniffi.tessera.formatCardExpiry

enum class CardPart { Number, Holder, Code, Expiry, Month, Year }

data class CardField(val id: AutofillId, val part: CardPart, val layout: ExpiryLayout? = null, val joined: Boolean = false, val options: List<String>? = null) {
    fun bundle(): Bundle = Bundle().apply {
        putParcelable(ID, id)
        putString(PART, part.name)
        putString(LAYOUT, layout?.name)
        putBoolean(JOINED, joined)
        options?.let { putStringArrayList(OPTIONS, ArrayList(it)) }
    }

    companion object {
        private const val ID = "id"
        private const val PART = "part"
        private const val LAYOUT = "layout"
        private const val JOINED = "joined"
        private const val OPTIONS = "options"

        fun from(bundle: Bundle): CardField? {
            val id = bundle.getParcelable(ID, AutofillId::class.java) ?: return null
            val part = CardPart.entries.firstOrNull { it.name == bundle.getString(PART) } ?: return null
            val layout = ExpiryLayout.entries.firstOrNull { it.name == bundle.getString(LAYOUT) }
            return CardField(id, part, layout, bundle.getBoolean(JOINED), bundle.getStringArrayList(OPTIONS))
        }
    }
}

object Cards {
    private val numberWords = Regex("""card.?(number|num|no)(?![a-z])|(?<![a-z])cc.?(number|num|no)(?![a-z])|(credit|debit).?card|kartennummer|num[eé]ro de (la )?carte|n[uú]mero de (la )?tarjeta|n[uú]mero do cart[aã]o|numero (della |di )?carta|numer karty|номер карты|номер банковской карты|カード番号""")
    private val holderWords = Regex("""card.?holder|holder.?name|name.?on.?(the.?)?card|(?<![a-z])cc.?name(?![a-z])|karteninhaber|titular de (la )?tarjeta|titular do cart[aã]o|titulaire de (la )?carte|titolare (della )?carta|posiadacz karty|владел[еь]ц карты|имя (на|владельца) карты|カード名義""")
    private val codeWords = Regex("""(?<![a-z])(cvc|cvv|cvn|csc|cvc2|cvv2)(?![a-z])|security.?code|card.?code|card.?verification|kartenprüfnummer|prüfnummer|sicherheitscode|c[oó]digo de seguridad|cryptogramme|c[oó]digo de seguran[cç]a|codice di sicurezza|kod zabezpieczaj|код безопасности|セキュリティコード""")
    private val expiryWords = Regex("""expir|(?<![a-z])exp(?![a-z])|valid.?(thru|through|until|till)|ablauf|gültig|caducidad|vencimiento|validade|scadenza|ważn|срок действия|действует до|有効期限""")
    private val cardContext = Regex("""(?<![a-z])cc(?![a-z])|card|karte|tarjeta|cart[aãe]|karty|карт|カード""")
    private val monthWords = Regex("""(?<![a-z])(month|mm|monat|mes|mois|mese|miesi[aą]c)(?![a-z])|месяц|(?<![a-zа-я])мм(?![a-zа-я])|月""")
    private val yearWords = Regex("""(?<![a-z])(year|yy|yyyy|jahr|jj|jjjj|a[nñ]o|aa|aaaa|ann[eé]e|anno|rok|rr|rrrr)(?![a-z])|год|(?<![a-zа-я])гг(гг)?(?![a-zа-я])|年""")
    private val fourDigitYear = Regex("""yyyy|jjjj|aaaa|rrrr|гггг""")
    private val twoDigitYear = Regex("""(?<![a-zа-я])(yy|jj|aa|rr|гг)(?![a-zа-я])""")

    fun hinted(hints: List<String>, autocomplete: String): CardPart? {
        val tokens = hints.map { it.lowercase() } + autocomplete.lowercase().split(' ').filter { it.isNotEmpty() }
        return tokens.firstNotNullOfOrNull { token ->
            when (token) {
                "creditcardnumber", "cc-number" -> CardPart.Number
                "creditcardsecuritycode", "cc-csc" -> CardPart.Code
                "creditcardexpirationdate", "cc-exp" -> CardPart.Expiry
                "creditcardexpirationmonth", "cc-exp-month" -> CardPart.Month
                "creditcardexpirationyear", "cc-exp-year" -> CardPart.Year
                "creditcardholdername", "cc-name" -> CardPart.Holder
                else -> null
            }
        }
    }

    fun worded(words: String): CardPart? {
        val month = monthWords.containsMatchIn(words)
        val year = yearWords.containsMatchIn(words)
        return when {
            codeWords.containsMatchIn(words) -> CardPart.Code
            expiryWords.containsMatchIn(words) || (cardContext.containsMatchIn(words) && (month || year)) -> when {
                month && !year -> CardPart.Month
                year && !month -> CardPart.Year
                else -> CardPart.Expiry
            }
            holderWords.containsMatchIn(words) -> CardPart.Holder
            numberWords.containsMatchIn(words) -> CardPart.Number
            else -> null
        }
    }

    fun isCardForm(hinted: List<CardPart>, worded: List<CardPart>): Boolean =
        hinted.isNotEmpty() || (CardPart.Number in worded && worded.any { it == CardPart.Code || it == CardPart.Expiry || it == CardPart.Month || it == CardPart.Year })

    fun layout(part: CardPart, maxLength: Int, words: String): ExpiryLayout? = when (part) {
        CardPart.Month -> ExpiryLayout.MONTH
        CardPart.Year -> when {
            maxLength == 2 -> ExpiryLayout.YEAR
            fourDigitYear.containsMatchIn(words) -> ExpiryLayout.FULL_YEAR
            twoDigitYear.containsMatchIn(words) -> ExpiryLayout.YEAR
            else -> ExpiryLayout.FULL_YEAR
        }
        CardPart.Expiry -> if (maxLength != 4 && fourDigitYear.containsMatchIn(words)) ExpiryLayout.MONTH_FULL_YEAR else ExpiryLayout.MONTH_YEAR
        else -> null
    }

    fun joined(part: CardPart, maxLength: Int): Boolean = part == CardPart.Expiry && maxLength == 4

    fun text(part: CardPart, layout: ExpiryLayout?, joined: Boolean, card: Map<String, String?>): String? {
        fun value(name: String) = card[name]?.trim()?.takeIf { it.isNotEmpty() }
        return when (part) {
            CardPart.Number -> value(CARD_NUMBER)?.let(::digits)
            CardPart.Holder -> value(CARD_HOLDER)
            CardPart.Code -> value(CARD_CVV)
            CardPart.Expiry, CardPart.Month, CardPart.Year -> layout
                ?.let { shape -> value(CARD_EXPIRY)?.let { formatCardExpiry(it, shape) } }
                ?.let { if (joined) it.filter(Char::isDigit) else it }
        }
    }

    fun option(part: CardPart, options: List<String>, expiry: CardExpiry?): Int? {
        if (expiry == null) return null
        val wanted = when (part) {
            CardPart.Month -> listOf(expiry.month.toInt())
            CardPart.Year -> listOf(expiry.year.toInt(), expiry.year.toInt() % 100)
            else -> return null
        }
        return options.indexOfFirst { option -> option.filter(Char::isDigit).toIntOrNull() in wanted }.takeIf { it >= 0 }
    }

    private fun digits(text: String): String = if (text.all { it.isDigit() || it == ' ' || it == '-' }) text.filter(Char::isDigit) else text
}
