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
import uniffi.tessera.CheckoutCard
import uniffi.tessera.CheckoutPart
import uniffi.tessera.CheckoutPhone
import uniffi.tessera.CheckoutShape
import uniffi.tessera.ExpiryLayout
import uniffi.tessera.checkoutOption
import uniffi.tessera.checkoutText

data class CardField(
    val id: AutofillId,
    val part: CheckoutPart,
    val layout: ExpiryLayout? = null,
    val joined: Boolean = false,
    val options: List<String>? = null,
    val dial: String? = null,
    val keepDial: Boolean = false,
    val codeField: Boolean = false,
    val phone: CheckoutPhone? = null,
) {
    val first: Boolean get() = options != null && (part == CheckoutPart.COUNTRY || part == CheckoutPart.REGION || part == CheckoutPart.PHONE_CODE)

    fun bundle(): Bundle = Bundle().apply {
        putParcelable(ID, id)
        putString(PART, part.name)
        putString(LAYOUT, layout?.name)
        putBoolean(JOINED, joined)
        options?.let { putStringArrayList(OPTIONS, ArrayList(it)) }
        putString(DIAL, dial)
        putBoolean(KEEP_DIAL, keepDial)
        putBoolean(CODE_FIELD, codeField)
        phone?.let {
            putString(PHONE_AUTOCOMPLETE, it.autocomplete)
            putStringArrayList(PHONE_HINTS, ArrayList(it.hints))
            putInt(PHONE_MAX_LENGTH, it.maxLength)
            putString(PHONE_COUNTRY, it.country)
        }
    }

    companion object {
        private const val ID = "id"
        private const val PART = "part"
        private const val LAYOUT = "layout"
        private const val JOINED = "joined"
        private const val OPTIONS = "options"
        private const val DIAL = "dial"
        private const val KEEP_DIAL = "keepDial"
        private const val CODE_FIELD = "codeField"
        private const val PHONE_AUTOCOMPLETE = "phoneAutocomplete"
        private const val PHONE_HINTS = "phoneHints"
        private const val PHONE_MAX_LENGTH = "phoneMaxLength"
        private const val PHONE_COUNTRY = "phoneCountry"

        fun from(bundle: Bundle): CardField? {
            val id = bundle.getParcelable(ID, AutofillId::class.java) ?: return null
            val part = CheckoutPart.entries.firstOrNull { it.name == bundle.getString(PART) } ?: return null
            val layout = ExpiryLayout.entries.firstOrNull { it.name == bundle.getString(LAYOUT) }
            return CardField(
                id,
                part,
                layout,
                bundle.getBoolean(JOINED),
                bundle.getStringArrayList(OPTIONS),
                bundle.getString(DIAL),
                bundle.getBoolean(KEEP_DIAL),
                bundle.getBoolean(CODE_FIELD),
                bundle.getStringArrayList(PHONE_HINTS)?.let { hints ->
                    CheckoutPhone(bundle.getString(PHONE_AUTOCOMPLETE).orEmpty(), hints, bundle.getInt(PHONE_MAX_LENGTH, -1), bundle.getString(PHONE_COUNTRY))
                },
            )
        }
    }
}

object Cards {
    fun card(fields: Map<String, String?>): CheckoutCard = CheckoutCard(
        number = fields[CARD_NUMBER],
        holder = fields[CARD_HOLDER],
        expiry = fields[CARD_EXPIRY],
        code = fields[CARD_CVV],
        name = fields[BILLING_NAME],
        email = fields[BILLING_EMAIL],
        phone = fields[BILLING_PHONE],
        line1 = fields[BILLING_LINE1],
        line2 = fields[BILLING_LINE2],
        city = fields[BILLING_CITY],
        region = fields[BILLING_REGION],
        postal = fields[BILLING_POSTAL],
        country = fields[BILLING_COUNTRY],
    )

    fun option(field: CardField, card: CheckoutCard): Int? = field.options?.let { checkoutOption(field.part, it, card)?.toInt() }

    fun text(field: CardField, card: CheckoutCard): String? =
        checkoutText(field.part, CheckoutShape(field.layout, field.joined), card, field.dial, field.keepDial, field.codeField, field.phone ?: CheckoutPhone("", emptyList(), -1, null))
}
