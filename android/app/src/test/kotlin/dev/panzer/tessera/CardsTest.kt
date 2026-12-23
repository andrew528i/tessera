package dev.panzer.tessera

import dev.panzer.tessera.autofill.CardPart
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
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.CardExpiry

class CardsTest {
    private val card = mapOf(CARD_NUMBER to "4111 1111 1111 1111", CARD_HOLDER to "Jane Doe", CARD_CVV to "123", CARD_EXPIRY to "08/29")

    @Test
    fun fourBoxesTakeTheExpiryWithoutASlash() {
        assertTrue(Cards.joined(CardPart.Expiry, 4))
        assertFalse(Cards.joined(CardPart.Expiry, 5))
        assertFalse(Cards.joined(CardPart.Year, 4))
    }

    @Test
    fun eachFieldGetsItsPartOfTheCard() {
        assertEquals("4111111111111111", Cards.text(CardPart.Number, null, false, card))
        assertEquals("4111111111111111", Cards.text(CardPart.Number, null, false, card + (CARD_NUMBER to "4111-1111-1111-1111")))
        assertEquals("not a number", Cards.text(CardPart.Number, null, false, card + (CARD_NUMBER to " not a number ")))
        assertEquals("Jane Doe", Cards.text(CardPart.Holder, null, false, card))
        assertEquals("123", Cards.text(CardPart.Code, null, false, card))
        assertNull(Cards.text(CardPart.Holder, null, false, card - CARD_HOLDER))
        assertNull(Cards.text(CardPart.Expiry, null, false, card))
    }

    @Test
    fun listsPickTheMonthAndYearByNumber() {
        val expiry = CardExpiry(8u, 2029u)
        assertEquals(8, Cards.option(CardPart.Month, listOf("Month") + (1..12).map { it.toString().padStart(2, '0') }, expiry, card))
        assertEquals(7, Cards.option(CardPart.Month, (1..12).map { "$it" }, expiry, card))
        assertEquals(4, Cards.option(CardPart.Year, listOf("Year", "2026", "2027", "2028", "2029"), expiry, card))
        assertEquals(3, Cards.option(CardPart.Year, listOf("26", "27", "28", "29"), expiry, card))
        assertNull(Cards.option(CardPart.Month, listOf("January", "February"), expiry, card))
        assertNull(Cards.option(CardPart.Number, listOf("1"), expiry, card))
        assertNull(Cards.option(CardPart.Month, listOf("08"), null, card))
    }

    @Test
    fun billingPartsGetTheCardsAddressAndTheNameFallsBackToTheHolder() {
        val billed = card + mapOf(
            BILLING_EMAIL to "jane@example.com",
            BILLING_PHONE to "+49 30 1234567",
            BILLING_LINE1 to "Unter den Linden 1",
            BILLING_LINE2 to " ",
            BILLING_CITY to "Berlin",
            BILLING_REGION to "Berlin",
            BILLING_POSTAL to "10117",
            BILLING_COUNTRY to "Germany",
        )
        assertEquals("Jane Doe", Cards.text(CardPart.Name, null, false, billed))
        assertEquals("Anna Doe", Cards.text(CardPart.Name, null, false, billed + (BILLING_NAME to "Anna Doe")))
        assertEquals("jane@example.com", Cards.text(CardPart.Email, null, false, billed))
        assertEquals("+49 30 1234567", Cards.text(CardPart.Phone, null, false, billed))
        assertEquals("Unter den Linden 1", Cards.text(CardPart.Line1, null, false, billed))
        assertNull("a blank line is not filled", Cards.text(CardPart.Line2, null, false, billed))
        assertEquals("10117", Cards.text(CardPart.Postal, null, false, billed))
        assertNull(Cards.text(CardPart.Postal, null, false, card))
        assertEquals(2, Cards.option(CardPart.Country, listOf("Country", "France", " germany "), null, billed))
        assertNull(Cards.option(CardPart.Country, listOf("DE", "FR"), null, billed))
        assertNull(Cards.option(CardPart.Region, listOf("Bavaria"), null, billed))
    }
}
