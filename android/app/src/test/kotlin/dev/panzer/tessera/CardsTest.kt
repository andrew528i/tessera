package dev.panzer.tessera

import dev.panzer.tessera.autofill.Cards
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
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.tessera.CheckoutCard

class CardsTest {
    @Test
    fun everySavedCardFieldReachesTheCoreUnderItsOwnName() {
        val fields = mapOf(
            CARD_NUMBER to "4111 1111 1111 1111",
            CARD_HOLDER to "Jane Doe",
            CARD_EXPIRY to "08/29",
            CARD_CVV to "123",
            BILLING_NAME to "Anna Doe",
            BILLING_EMAIL to "jane@example.com",
            BILLING_PHONE to "+374 91 482 827",
            BILLING_LINE1 to "Unter den Linden 1",
            BILLING_LINE2 to "Apt 4",
            BILLING_CITY to "Berlin",
            BILLING_REGION to "Berlin",
            BILLING_POSTAL to "10117",
            BILLING_COUNTRY to "Germany",
        )
        val expected = CheckoutCard(
            number = "4111 1111 1111 1111",
            holder = "Jane Doe",
            expiry = "08/29",
            code = "123",
            name = "Anna Doe",
            email = "jane@example.com",
            phone = "+374 91 482 827",
            line1 = "Unter den Linden 1",
            line2 = "Apt 4",
            city = "Berlin",
            region = "Berlin",
            postal = "10117",
            country = "Germany",
        )
        assertEquals(expected, Cards.card(fields))
    }
}
