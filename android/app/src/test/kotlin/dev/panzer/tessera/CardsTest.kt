package dev.panzer.tessera

import dev.panzer.tessera.autofill.CardPart
import dev.panzer.tessera.autofill.Cards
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
import uniffi.tessera.ExpiryLayout

class CardsTest {
    private val card = mapOf(CARD_NUMBER to "4111 1111 1111 1111", CARD_HOLDER to "Jane Doe", CARD_CVV to "123", CARD_EXPIRY to "08/29")

    @Test
    fun hintsAndAutocompleteNameTheCardFields() {
        assertEquals(CardPart.Number, Cards.hinted(listOf("creditCardNumber"), ""))
        assertEquals(CardPart.Code, Cards.hinted(listOf("creditCardSecurityCode"), ""))
        assertEquals(CardPart.Expiry, Cards.hinted(listOf("creditCardExpirationDate"), ""))
        assertEquals(CardPart.Month, Cards.hinted(listOf("creditCardExpirationMonth"), ""))
        assertEquals(CardPart.Year, Cards.hinted(listOf("creditCardExpirationYear"), ""))
        assertEquals(CardPart.Number, Cards.hinted(emptyList(), "billing cc-number"))
        assertEquals(CardPart.Expiry, Cards.hinted(emptyList(), "cc-exp"))
        assertEquals(CardPart.Month, Cards.hinted(emptyList(), "cc-exp-month"))
        assertEquals(CardPart.Year, Cards.hinted(emptyList(), "section-pay cc-exp-year"))
        assertEquals(CardPart.Code, Cards.hinted(emptyList(), "cc-csc"))
        assertEquals(CardPart.Holder, Cards.hinted(emptyList(), "cc-name"))
        assertNull(Cards.hinted(listOf("password"), "current-password"))
        assertNull(Cards.hinted(emptyList(), "one-time-code"))
    }

    @Test
    fun labelsInSeveralLanguagesNameTheCardFields() {
        assertEquals(CardPart.Number, Cards.worded("card number"))
        assertEquals(CardPart.Number, Cards.worded("cc_number"))
        assertEquals(CardPart.Number, Cards.worded("номер карты"))
        assertEquals(CardPart.Number, Cards.worded("kartennummer"))
        assertEquals(CardPart.Number, Cards.worded("número de tarjeta"))
        assertEquals(CardPart.Code, Cards.worded("cvc"))
        assertEquals(CardPart.Code, Cards.worded("cvv2"))
        assertEquals(CardPart.Code, Cards.worded("card security code"))
        assertEquals(CardPart.Expiry, Cards.worded("expiry date mm/yy"))
        assertEquals(CardPart.Expiry, Cards.worded("срок действия мм/гг"))
        assertEquals(CardPart.Month, Cards.worded("exp month"))
        assertEquals(CardPart.Year, Cards.worded("cc-exp-year yyyy"))
        assertEquals(CardPart.Month, Cards.worded("card month"))
        assertEquals(CardPart.Holder, Cards.worded("name on card"))
        assertEquals(CardPart.Holder, Cards.worded("cardholder"))
        assertNull(Cards.worded("username"))
        assertNull(Cards.worded("verification code"))
        assertNull(Cards.worded("birth month"))
        assertNull(Cards.worded("year"))
    }

    @Test
    fun onlyACardNumberWithAnExpiryOrCodeMakesAFormOfLabelsACardForm() {
        assertTrue(Cards.isCardForm(listOf(CardPart.Number), emptyList()))
        assertTrue(Cards.isCardForm(emptyList(), listOf(CardPart.Number, CardPart.Expiry)))
        assertTrue(Cards.isCardForm(emptyList(), listOf(CardPart.Number, CardPart.Code)))
        assertFalse("a library card number with a PIN is a login", Cards.isCardForm(emptyList(), listOf(CardPart.Number)))
        assertFalse("a security code alone is a sign-in code", Cards.isCardForm(emptyList(), listOf(CardPart.Code)))
        assertFalse(Cards.isCardForm(emptyList(), listOf(CardPart.Expiry, CardPart.Code)))
    }

    @Test
    fun theExpiryShapeFollowsTheField() {
        assertEquals(ExpiryLayout.MONTH_YEAR, Cards.layout(CardPart.Expiry, -1, "expiry"))
        assertEquals(ExpiryLayout.MONTH_YEAR, Cards.layout(CardPart.Expiry, 7, "mm / yy"))
        assertEquals(ExpiryLayout.MONTH_YEAR, Cards.layout(CardPart.Expiry, 4, "mm/yyyy"))
        assertEquals(ExpiryLayout.MONTH_FULL_YEAR, Cards.layout(CardPart.Expiry, -1, "mm/yyyy"))
        assertEquals(ExpiryLayout.MONTH_FULL_YEAR, Cards.layout(CardPart.Expiry, -1, "мм/гггг"))
        assertEquals(ExpiryLayout.MONTH, Cards.layout(CardPart.Month, 2, "exp month"))
        assertEquals(ExpiryLayout.YEAR, Cards.layout(CardPart.Year, 2, "exp year"))
        assertEquals(ExpiryLayout.YEAR, Cards.layout(CardPart.Year, -1, "exp year yy"))
        assertEquals(ExpiryLayout.FULL_YEAR, Cards.layout(CardPart.Year, -1, "exp year"))
        assertEquals(ExpiryLayout.FULL_YEAR, Cards.layout(CardPart.Year, 4, "jjjj"))
        assertNull(Cards.layout(CardPart.Number, 19, "card number"))
        assertTrue("four boxes take the expiry without a slash", Cards.joined(CardPart.Expiry, 4))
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
        assertEquals(8, Cards.option(CardPart.Month, listOf("Month") + (1..12).map { it.toString().padStart(2, '0') }, expiry))
        assertEquals(7, Cards.option(CardPart.Month, (1..12).map { "$it" }, expiry))
        assertEquals(4, Cards.option(CardPart.Year, listOf("Year", "2026", "2027", "2028", "2029"), expiry))
        assertEquals(3, Cards.option(CardPart.Year, listOf("26", "27", "28", "29"), expiry))
        assertNull(Cards.option(CardPart.Month, listOf("January", "February"), expiry))
        assertNull(Cards.option(CardPart.Number, listOf("1"), expiry))
        assertNull(Cards.option(CardPart.Month, listOf("08"), null))
    }
}
