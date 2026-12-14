package dev.panzer.tessera

import dev.panzer.tessera.ui.CARD_CVV
import dev.panzer.tessera.ui.CARD_EXPIRY
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.CARD_PIN
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.maskedValue
import dev.panzer.tessera.ui.shownValue
import org.junit.Assert.assertEquals
import org.junit.Test

class CardValuesTest {
    @Test
    fun aCardNumberIsShownInGroupsOfFourAndHiddenDownToItsEnding() {
        assertEquals("4111 1111 1111 1111", shownValue(CARD_NUMBER, "4111111111111111"))
        assertEquals("4111 1111 1111 1111", shownValue(CARD_NUMBER, "4111 1111 1111 1111"))
        assertEquals("3782 8224 6310 005", shownValue(CARD_NUMBER, "378282246310005"))
        assertEquals("•••• •••• •••• 1111", maskedValue(CARD_NUMBER, "4111 1111 1111 1111"))
        assertEquals("•••• •••• •••0 005", maskedValue(CARD_NUMBER, "378282246310005"))
        assertEquals("not a number", shownValue(CARD_NUMBER, "not a number"))
    }

    @Test
    fun anExpiryWithoutASlashGetsOne() {
        assertEquals("04/29", shownValue(CARD_EXPIRY, "0429"))
        assertEquals("04/2029", shownValue(CARD_EXPIRY, "042029"))
        assertEquals("04/29", shownValue(CARD_EXPIRY, "04/29"))
        assertEquals("April 2029", shownValue(CARD_EXPIRY, "April 2029"))
    }

    @Test
    fun shortSecretsAreHiddenWithAsManyDotsAsDigits() {
        assertEquals("•••", maskedValue(CARD_CVV, "123"))
        assertEquals("••••", maskedValue(CARD_CVV, "1234"))
        assertEquals("••••", maskedValue(CARD_PIN, "0000"))
        assertEquals("••••••••••••", maskedValue(PASSWORD, "correct horse battery staple"))
    }
}
