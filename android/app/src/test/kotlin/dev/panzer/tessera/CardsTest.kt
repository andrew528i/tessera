package dev.panzer.tessera

import dev.panzer.tessera.autofill.CardPart
import dev.panzer.tessera.autofill.Cards
import dev.panzer.tessera.autofill.Section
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
        assertEquals(8, Cards.option(CardPart.Month, listOf("Month") + (1..12).map { it.toString().padStart(2, '0') }, expiry, card))
        assertEquals(7, Cards.option(CardPart.Month, (1..12).map { "$it" }, expiry, card))
        assertEquals(4, Cards.option(CardPart.Year, listOf("Year", "2026", "2027", "2028", "2029"), expiry, card))
        assertEquals(3, Cards.option(CardPart.Year, listOf("26", "27", "28", "29"), expiry, card))
        assertNull(Cards.option(CardPart.Month, listOf("January", "February"), expiry, card))
        assertNull(Cards.option(CardPart.Number, listOf("1"), expiry, card))
        assertNull(Cards.option(CardPart.Month, listOf("08"), null, card))
    }

    @Test
    fun checkoutHintsAndLabelsNameTheBillingAddressFields() {
        assertEquals(CardPart.Postal, Cards.billingHinted(listOf("postalCode"), ""))
        assertEquals(CardPart.Email, Cards.billingHinted(listOf("emailAddress"), ""))
        assertEquals(CardPart.Phone, Cards.billingHinted(listOf("phone"), ""))
        assertEquals(CardPart.Line1, Cards.billingHinted(listOf("postalAddress"), ""))
        assertEquals(CardPart.City, Cards.billingHinted(listOf("postalAddressLocality"), ""))
        assertEquals(CardPart.Country, Cards.billingHinted(listOf("postalAddressCountry"), ""))
        assertEquals(CardPart.Line1, Cards.billingHinted(emptyList(), "billing address-line1"))
        assertEquals(CardPart.Line2, Cards.billingHinted(emptyList(), "billing address-line2"))
        assertEquals(CardPart.City, Cards.billingHinted(emptyList(), "billing address-level2"))
        assertEquals(CardPart.Region, Cards.billingHinted(emptyList(), "billing address-level1"))
        assertEquals(CardPart.Postal, Cards.billingHinted(emptyList(), "section-pay billing postal-code"))
        assertEquals(CardPart.Country, Cards.billingHinted(emptyList(), "country-name"))
        assertEquals(CardPart.Name, Cards.billingHinted(emptyList(), "billing name"))
        assertEquals(CardPart.Phone, Cards.billingHinted(emptyList(), "tel"))
        assertTrue("a shipping address is not the billing address", Cards.shipping("shipping postal-code", "", null))
        assertTrue(Cards.shipping("", "shipping zip code", null))
        assertTrue(Cards.shipping("", "lieferadresse straße", null))
        assertTrue(Cards.shipping("", "адрес доставки", null))
        assertTrue("a field under a delivery heading belongs to it", Cards.shipping("", "street address", Section.Shipping))
        assertFalse("a billing field stays billing under any heading", Cards.shipping("billing address-line1", "street address", Section.Shipping))
        assertFalse(Cards.shipping("", "billing street address", Section.Shipping))
        assertFalse(Cards.shipping("", "street address", Section.Billing))
        assertFalse(Cards.shipping("", "street address", null))
        assertEquals(Section.Shipping, Cards.section("Delivery address"))
        assertEquals(Section.Shipping, Cards.section("Adresse de livraison"))
        assertEquals(Section.Billing, Cards.section("Billing address"))
        assertEquals(Section.Billing, Cards.section("Rechnungsadresse"))
        assertNull("a choice that names both is no heading", Cards.section("Billing address same as shipping"))
        assertNull("a long text is no heading", Cards.section("We ship to most countries; delivery takes three to five working days"))
        assertNull(Cards.section("Payment"))
        assertNull(Cards.billingHinted(listOf("password"), "current-password"))
        assertTrue(Cards.billingSection("section-pay billing postal-code"))
        assertFalse(Cards.billingSection("postal-code"))

        assertEquals(CardPart.Postal, Cards.billingWorded("zip code"))
        assertEquals(CardPart.Postal, Cards.billingWorded("plz"))
        assertEquals(CardPart.Postal, Cards.billingWorded("почтовый индекс"))
        assertEquals(CardPart.Email, Cards.billingWorded("e-mail for the receipt"))
        assertEquals(CardPart.Email, Cards.billingWorded("электронная почта"))
        assertEquals(CardPart.Line1, Cards.billingWorded("почтовый адрес"))
        assertEquals(CardPart.Phone, Cards.billingWorded("mobile phone"))
        assertEquals(CardPart.Phone, Cards.billingWorded("телефон"))
        assertEquals(CardPart.Line1, Cards.billingWorded("street address"))
        assertEquals(CardPart.Line1, Cards.billingWorded("straße und hausnummer"))
        assertEquals(CardPart.Line2, Cards.billingWorded("address line 2"))
        assertEquals(CardPart.Line2, Cards.billingWorded("apartment, suite"))
        assertEquals(CardPart.City, Cards.billingWorded("city"))
        assertEquals(CardPart.City, Cards.billingWorded("ort"))
        assertEquals(CardPart.Region, Cards.billingWorded("state"))
        assertEquals(CardPart.Region, Cards.billingWorded("область"))
        assertEquals(CardPart.Country, Cards.billingWorded("country"))
        assertEquals(CardPart.Country, Cards.billingWorded("land"))
        assertEquals(CardPart.Name, Cards.billingWorded("full name"))
        assertEquals(CardPart.Name, Cards.billingWorded("name"))
        assertNull("a first name is only part of the name", Cards.billingWorded("first name"))
        assertNull(Cards.billingWorded("username"))
        assertNull(Cards.billingWorded("port"))
        assertNull(Cards.billingWorded("shortcut"))
        assertNull(Cards.billingWorded("message"))
        assertEquals("a postal address is a street, not a code", CardPart.Line1, Cards.billingWorded("postal address"))
        assertEquals(CardPart.Line1, Cards.billingWorded("adresse postale"))
        assertEquals(CardPart.Line1, Cards.billingWorded("dirección postal"))
        assertEquals(CardPart.Postal, Cards.billingWorded("postal code"))
        assertNull("a dialling code is not a country", Cards.billingWorded("country code"))
        assertNull(Cards.billingWorded("phone prefix"))
        assertNull("a bare Nom or Nombre is the family or given name next to Prénom or Apellidos", Cards.billingWorded("nom"))
        assertNull(Cards.billingWorded("nombre"))
        assertEquals(CardPart.Name, Cards.billingWorded("nom complet"))
        assertNull(Cards.billingWorded("prénom"))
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
