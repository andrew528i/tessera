package dev.panzer.tessera

import android.content.Context
import android.content.res.Configuration
import android.text.format.DateUtils
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.ui.components.ago
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TimeTest {
    private val now = 1_800_000_000_000L

    private fun context(locale: Locale): Context {
        val base = InstrumentationRegistry.getInstrumentation().targetContext
        return base.createConfigurationContext(Configuration(base.resources.configuration).apply { setLocale(locale) })
    }

    @Test
    fun relativeTimesFitInTheMiddleOfASentence() {
        val english = context(Locale.US)
        assertEquals("just now", ago(english, now - 20_000, now))
        assertEquals("16 hours ago", ago(english, now - 16 * DateUtils.HOUR_IN_MILLIS, now))
        assertEquals("German does not start the phrase with a capital", "vor 16 Stunden", ago(context(Locale.GERMANY), now - 16 * DateUtils.HOUR_IN_MILLIS, now))
        assertEquals("5 минут назад", ago(context(Locale.forLanguageTag("ru-RU")), now - 5 * DateUtils.MINUTE_IN_MILLIS, now))
        assertEquals("2 days ago", ago(english, now - 2 * DateUtils.DAY_IN_MILLIS - 1000, now))
    }
}
