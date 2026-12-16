package dev.panzer.tessera

import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.generator
import dev.panzer.tessera.data.signupGenerator
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.tessera.Style

class GeneratorSettingsTest {
    @Test
    fun strongIsTheDefaultAndUnknownChoicesFallBackToIt() {
        assertEquals(Style.STRONG to 20, AppSettings().generator())
        assertEquals(Style.STRONG to 20, AppSettings(generatorStyle = "Diceware", generatorLength = 6).generator())
    }

    @Test
    fun eachStyleKeepsItsLengthWithinItsOwnRange() {
        assertEquals(Style.WORDS to 4, AppSettings(generatorStyle = "WORDS").generator())
        assertEquals(Style.WORDS to 7, AppSettings(generatorStyle = "WORDS", generatorLength = 7).generator())
        assertEquals("twenty words is a letters length, not a word count", Style.WORDS to 4, AppSettings(generatorStyle = "WORDS", generatorLength = 20).generator())
        assertEquals(Style.PIN to 9, AppSettings(generatorStyle = "PIN", generatorLength = 9).generator())
        assertEquals(Style.PIN to 6, AppSettings(generatorStyle = "PIN", generatorLength = 40).generator())
        assertEquals(Style.SYMBOLS to 32, AppSettings(generatorStyle = "SYMBOLS", generatorLength = 32).generator())
        assertEquals(Style.LETTERS to 20, AppSettings(generatorStyle = "LETTERS", generatorLength = 4).generator())
    }

    @Test
    fun signUpFormsNeverGetAPin() {
        assertEquals(Style.STRONG to 20, AppSettings(generatorStyle = "PIN", generatorLength = 6).signupGenerator())
        assertEquals(Style.WORDS to 5, AppSettings(generatorStyle = "WORDS", generatorLength = 5).signupGenerator())
        assertEquals(Style.SYMBOLS to 32, AppSettings(generatorStyle = "SYMBOLS", generatorLength = 32).signupGenerator())
    }
}
