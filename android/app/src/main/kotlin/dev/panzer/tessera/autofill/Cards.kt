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
import uniffi.tessera.CheckoutPart
import uniffi.tessera.ExpiryLayout
import uniffi.tessera.formatCardExpiry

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
    fun part(part: CheckoutPart): CardPart = when (part) {
        CheckoutPart.NUMBER -> CardPart.Number
        CheckoutPart.HOLDER -> CardPart.Holder
        CheckoutPart.CODE -> CardPart.Code
        CheckoutPart.EXPIRY -> CardPart.Expiry
        CheckoutPart.MONTH -> CardPart.Month
        CheckoutPart.YEAR -> CardPart.Year
        CheckoutPart.NAME -> CardPart.Name
        CheckoutPart.EMAIL -> CardPart.Email
        CheckoutPart.PHONE -> CardPart.Phone
        CheckoutPart.LINE1 -> CardPart.Line1
        CheckoutPart.LINE2 -> CardPart.Line2
        CheckoutPart.CITY -> CardPart.City
        CheckoutPart.REGION -> CardPart.Region
        CheckoutPart.POSTAL -> CardPart.Postal
        CheckoutPart.COUNTRY -> CardPart.Country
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
