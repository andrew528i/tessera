package dev.panzer.tessera.autofill

import android.os.Bundle
import android.view.autofill.AutofillId
import dev.panzer.tessera.ui.BILLING_CITY
import dev.panzer.tessera.ui.BILLING_COUNTRY
import dev.panzer.tessera.ui.BILLING_EMAIL
import dev.panzer.tessera.ui.BILLING_LINE1
import dev.panzer.tessera.ui.BILLING_LINE2
import dev.panzer.tessera.ui.BILLING_NAME
import dev.panzer.tessera.ui.BILLING_PHONE
import dev.panzer.tessera.ui.BILLING_POSTAL
import dev.panzer.tessera.ui.BILLING_REGION
import dev.panzer.tessera.ui.CARD_CVV
import dev.panzer.tessera.ui.CARD_EXPIRY
import dev.panzer.tessera.ui.CARD_HOLDER
import dev.panzer.tessera.ui.CARD_NUMBER
import uniffi.tessera.CardExpiry
import uniffi.tessera.ExpiryLayout
import uniffi.tessera.formatCardExpiry

enum class Section { Shipping, Billing }

private const val SECTION_TEXT = 40

enum class CardPart { Number, Holder, Code, Expiry, Month, Year, Name, Email, Phone, Line1, Line2, City, Region, Postal, Country }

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
    private val postalWords = Regex("""zip|post.?code|postal.?code|(?<![a-z])plz(?![a-z])|postleitzahl|c[oó]digo postal|code postal|(?<![a-z])cap(?![a-z])|(?<![a-z])cep(?![a-z])|kod pocztowy|индекс|郵便番号""")
    private val emailWords = Regex("""e.?mail|correo|courriel|электронн|эл\. ?почт|メール""")
    private val phoneWords = Regex("""phone|mobile|(?<![a-z])tel(?![a-z])|telefon|tel[eé]fono|t[eé]l[eé]phone|telefone|телефон|電話""")
    private val line2Words = Regex("""address.?(line)?.?2|(?<![a-z])apt(?![a-z])|apartment|suite|adresszusatz|адрес.?2|строка.?2""")
    private val line1Words = Regex("""address|street|adresse|stra(ß|ss)e|direcci[oó]n|endere[cç]o|indirizzo|(?<![a-z])adres(?![a-z])|ulica|адрес|улица|住所""")
    private val cityWords = Regex("""city|town|(?<![a-z])(stadt|ort|ciudad|ville|cidade|citt[aà]|miasto|localit[yàé]|locality)(?![a-z])|город|市区町村""")
    private val regionWords = Regex("""(?<![a-z])(state|province|region|county|bundesland|provincia|estado|r[eé]gion|regione|wojew[oó]dztwo)(?![a-z])|област|регион|都道府県""")
    private val countryWords = Regex("""country|(?<![a-z])(land|pa[ií]s|pays|paese|kraj)(?![a-z])|страна|国""")
    private val countryCodeWords = Regex("""(country|calling|dial|phone).?(code|prefix)|vorwahl|indicatif|prefijo|prefisso|код страны""")
    private val nameWords = Regex("""(?<![a-z])name(?![a-z])|vollst[aä]ndiger name|nombre completo|nom complet|nome completo|imi[eę] i nazwisko|имя и фамилия|фио|氏名""")
    private val shippingWords = Regex("""shipping|ship.?to|deliver|recipient|liefer|livraison|env[ií]o|entrega|spedizione|consegna|dostaw|доставк|получател|配送|お届け""")
    private val billingWords = Regex("""billing|bill.?to|invoice|rechnung|factura|fatturazione|cobran[cç]a|rozliczen|płatnik|плат[её]ж|請求""")
    private val partialNameWords = Regex("""first|last|given|family|middle|user|company|vorname|nachname|firma|nombre de usuario|pr[eé]nom""")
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

    fun billingHinted(hints: List<String>, autocomplete: String): CardPart? {
        val tokens = autocomplete.lowercase().split(' ').filter { it.isNotEmpty() }
        return (hints.map { it.lowercase() } + tokens).firstNotNullOfOrNull { token ->
            when (token) {
                "name", "personname" -> CardPart.Name
                "emailaddress", "email" -> CardPart.Email
                "phone", "phonenumber", "phonenational", "tel", "tel-national" -> CardPart.Phone
                "postaladdress", "postaladdressstreetaddress", "street-address", "address-line1" -> CardPart.Line1
                "postaladdressextendedaddress", "postaladdressapt", "address-line2" -> CardPart.Line2
                "postaladdresslocality", "address-level2" -> CardPart.City
                "postaladdressregion", "address-level1" -> CardPart.Region
                "postalcode", "postal-code" -> CardPart.Postal
                "postaladdresscountry", "country", "country-name" -> CardPart.Country
                else -> null
            }
        }
    }

    fun billingSection(autocomplete: String): Boolean = "billing" in autocomplete.lowercase().split(' ')

    fun section(text: String): Section? {
        val lower = text.lowercase()
        if (lower.length > SECTION_TEXT) return null
        val shipping = shippingWords.containsMatchIn(lower)
        val billing = billingWords.containsMatchIn(lower)
        return when {
            shipping == billing -> null
            shipping -> Section.Shipping
            else -> Section.Billing
        }
    }

    fun shipping(autocomplete: String, words: String, section: Section?): Boolean {
        if (billingSection(autocomplete) || billingWords.containsMatchIn(words)) return false
        return "shipping" in autocomplete.lowercase().split(' ') || shippingWords.containsMatchIn(words) || section == Section.Shipping
    }

    fun billingWorded(words: String): CardPart? = when {
        countryCodeWords.containsMatchIn(words) -> null
        postalWords.containsMatchIn(words) -> CardPart.Postal
        emailWords.containsMatchIn(words) -> CardPart.Email
        phoneWords.containsMatchIn(words) -> CardPart.Phone
        line2Words.containsMatchIn(words) -> CardPart.Line2
        line1Words.containsMatchIn(words) -> CardPart.Line1
        cityWords.containsMatchIn(words) -> CardPart.City
        regionWords.containsMatchIn(words) -> CardPart.Region
        countryWords.containsMatchIn(words) -> CardPart.Country
        nameWords.containsMatchIn(words) && !partialNameWords.containsMatchIn(words) -> CardPart.Name
        else -> null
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
            else -> billing(part, card)
        }
    }

    fun option(part: CardPart, options: List<String>, expiry: CardExpiry?, card: Map<String, String?>): Int? {
        if (part != CardPart.Month && part != CardPart.Year) {
            val wanted = billing(part, card) ?: return null
            return options.indexOfFirst { it.trim().equals(wanted, ignoreCase = true) }.takeIf { it >= 0 }
        }
        if (expiry == null) return null
        val wanted = if (part == CardPart.Month) listOf(expiry.month.toInt()) else listOf(expiry.year.toInt(), expiry.year.toInt() % 100)
        return options.indexOfFirst { option -> option.filter(Char::isDigit).toIntOrNull() in wanted }.takeIf { it >= 0 }
    }

    private fun billing(part: CardPart, card: Map<String, String?>): String? {
        fun value(name: String) = card[name]?.trim()?.takeIf { it.isNotEmpty() }
        return when (part) {
            CardPart.Name -> value(BILLING_NAME) ?: value(CARD_HOLDER)
            CardPart.Email -> value(BILLING_EMAIL)
            CardPart.Phone -> value(BILLING_PHONE)
            CardPart.Line1 -> value(BILLING_LINE1)
            CardPart.Line2 -> value(BILLING_LINE2)
            CardPart.City -> value(BILLING_CITY)
            CardPart.Region -> value(BILLING_REGION)
            CardPart.Postal -> value(BILLING_POSTAL)
            CardPart.Country -> value(BILLING_COUNTRY)
            else -> null
        }
    }

    private fun digits(text: String): String = if (text.all { it.isDigit() || it == ' ' || it == '-' }) text.filter(Char::isDigit) else text
}
