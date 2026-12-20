package dev.panzer.tessera

import dev.panzer.tessera.data.SmsCode
import dev.panzer.tessera.data.SmsCodes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SmsCodesTest {
    @Test
    fun codesAreFoundInTheMessagesServicesActuallySend() {
        mapOf(
            "Код подтверждения: 482913. Никому не сообщайте его" to "482913",
            "482913 — ваш код для входа в Госуслуги" to "482913",
            "Ваш код 4829. Списание 2500 р. по карте *1234" to "4829",
            "Списание 2 500,00 RUB. Карта *1234. Код: 9921" to "9921",
            "G-551204 is your Google verification code." to "551204",
            "Your Uber code: 1234. Never share this code." to "1234",
            "Use 739 104 to confirm your sign in to Microsoft" to "739104",
            "Telegram code: 72913\n\nYou can also tap on this link to log in" to "72913",
            "Пароль для входа: 5521. Действует до 31.12.2026" to "5521",
            "Каршеринг: код 3307 для подтверждения номера +79161234567" to "3307",
            "PIN-код 8852 для подписи документа" to "8852",
            "<#> Код 4721 для входа\nFA+9qCX9VSu" to "4721",
            "Steam Guard code: 5K7QX" to "5K7QX",
            "Your login code is AB12CD" to "AB12CD",
            "Код для входа 6612. Не сообщайте его. Поддержка +7 916 123 45 67" to "6612",
            "Ваш код подтверждения 552 019" to "552019",
        ).forEach { (message, code) -> assertEquals(message, code, SmsCodes.extract(message)) }
    }

    @Test
    fun messagesWithoutACodeGiveNothing() {
        listOf(
            "Списание 1500 р. Баланс 23000 р.",
            "Ваш заказ 1234567 доставлен",
            "Перевод 15000 ₽ от Ивана, код операции не требуется",
            "Звоните 8 800 555 35 35",
            "Встреча 12.03.2026 в 15:30",
            "Код плательщика указан в договоре",
            "Your code is in the email we sent to you",
            "Подтвердите вход по звонку с номера +7 916 123 45 67",
            "Код из письма отправлен на почту, номер заявки 88 31",
        ).forEach { message -> assertNull(message, SmsCodes.extract(message)) }
    }

    @Test
    fun theStoreKeepsTheNewestFreshCodesOnce() {
        val start = 1_000_000_000L
        SmsCodes.remember(SmsCode("111111", "Bank", start))
        SmsCodes.remember(SmsCode("222222", "Shop", start + 1_000))
        SmsCodes.remember(SmsCode("111111", "bank", start + 2_000))
        assertEquals(listOf("111111", "222222"), SmsCodes.fresh(start + 3_000).map { it.code })
        repeat(4) { SmsCodes.remember(SmsCode("33333$it", "Bank", start + 4_000 + it)) }
        assertEquals(3, SmsCodes.fresh(start + 5_000).size)
        assertEquals("333333", SmsCodes.latest(start + 5_000)?.code)
        assertNull(SmsCodes.latest(start + 5_000 + SmsCodes.LIFETIME_MILLIS))
    }

    @Test
    fun aUsedCodeIsNotOfferedAgainButStillCountsAsRecent() {
        val start = 2_000_000_000L
        SmsCodes.remember(SmsCode("444444", "Avito", start))
        SmsCodes.remember(SmsCode("555555", "Avito", start + 1_000))
        SmsCodes.markUsed("555555", start + 2_000)
        assertEquals("444444", SmsCodes.latest(start + 3_000)?.code)
        assertTrue(SmsCodes.isRecent("555555", start + 3_000))
        assertTrue(SmsCodes.isRecent("444444", start + 3_000))
        assertFalse(SmsCodes.isRecent("999999", start + 3_000))
        assertFalse(SmsCodes.isRecent("555555", start + 2_000 + SmsCodes.LIFETIME_MILLIS))
    }

    @Test
    fun codesFromMailKeepTheirAppAndMatchTheBoxCountStrictly() {
        val start = 3_000_000_000L
        SmsCodes.remember(SmsCode("482913", "Bank", start))
        SmsCodes.remember(SmsCode("734250", "Zoom", start + 1_000, app = "Gmail"))
        assertEquals(listOf("734250", "482913"), SmsCodes.offered(start + 2_000).map { it.code })
        assertEquals(listOf("734250", "482913"), SmsCodes.offered(start + 2_000, length = 6).map { it.code })
        assertTrue(SmsCodes.offered(start + 2_000, length = 4).isEmpty())
        assertEquals("Gmail", SmsCodes.latest(start + 2_000)?.app)
    }
}
