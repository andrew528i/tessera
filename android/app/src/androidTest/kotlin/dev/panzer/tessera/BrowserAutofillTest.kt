package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.BrowserAutofill
import dev.panzer.tessera.data.BrowserAutofillState
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class BrowserAutofillTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val product = BrowserAutofill.Product("chrome", "Chrome", listOf(FakeAutofillModeProvider.PACKAGE), true)

    @After
    fun reset() {
        FakeAutofillModeProvider.state = null
        BrowserAutofill.overrideForTests = null
    }

    private fun status(state: Int?, needsSetting: Boolean = true): dev.panzer.tessera.data.BrowserAutofillStatus {
        FakeAutofillModeProvider.state = state
        return BrowserAutofill.inspect(
            context,
            products = listOf(product.copy(needsSetting = needsSetting)),
            installed = { it == FakeAutofillModeProvider.PACKAGE },
        ).single()
    }

    @Test
    fun theFakeProviderDecidesWhetherTheHintMatters() {
        val off = status(0)
        assertEquals(BrowserAutofillState.Off, off.state)
        assertTrue("an off switch needs the hint", off.needsAttention)
        assertEquals(FakeAutofillModeProvider.PACKAGE, off.packageName)

        val on = status(1)
        assertEquals(BrowserAutofillState.On, on.state)
        assertFalse("an on switch hides the hint", on.needsAttention)

        val unreadable = status(null)
        assertEquals(BrowserAutofillState.Unknown, unreadable.state)
        assertTrue("a browser that needs the setting shows the hint when it cannot be read", unreadable.needsAttention)

        val optionalUnreadable = status(null, needsSetting = false)
        assertEquals(BrowserAutofillState.Unknown, optionalUnreadable.state)
        assertFalse("an optional browser stays quiet when it cannot be read", optionalUnreadable.needsAttention)

        val absent = BrowserAutofill.inspect(context, products = listOf(product), installed = { false })
        assertTrue("an absent browser produces no status", absent.isEmpty())
    }

    @Test
    fun severalChannelsBecomeOneBrowserAndTheOffChannelIsNamed() {
        val two = product.copy(packages = listOf("one.channel", "two.channel"))
        val mixed = BrowserAutofill.inspect(
            context,
            products = listOf(two),
            installed = { true },
            read = { if (it == "one.channel") BrowserAutofillState.On else BrowserAutofillState.Off },
        ).single()
        assertEquals(BrowserAutofillState.Off, mixed.state)
        assertEquals("two.channel", mixed.packageName)
        assertTrue(mixed.needsAttention)

        val allOn = BrowserAutofill.inspect(context, products = listOf(two), installed = { true }, read = { BrowserAutofillState.On }).single()
        assertEquals(BrowserAutofillState.On, allOn.state)
        assertFalse(allOn.needsAttention)
    }

    @Test
    fun aMissingProviderIsUnknownAndNotCrashing() {
        val missing = BrowserAutofill.Product("missing", "Missing", listOf("no.such.package"), true)
        val found = BrowserAutofill.inspect(context, products = listOf(missing), installed = { true }).single()
        assertEquals(BrowserAutofillState.Unknown, found.state)
        assertTrue(found.needsAttention)
    }
}
