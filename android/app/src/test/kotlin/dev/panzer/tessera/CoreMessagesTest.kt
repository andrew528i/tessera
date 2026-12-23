package dev.panzer.tessera

import dev.panzer.tessera.data.CoreMessages
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CoreMessagesTest {
    private val sources = listOf("core/src", "net/src", "ffi/src").map { File("../../$it") }
    private val literal = Regex("""(?:\binvalid\(|Error::Invalid\(|\bdetail:\s*)(?:format!\()?"((?:[^"\\]|\\.)*)"""")

    private fun rustMessages(): Set<String> = sources
        .flatMap { directory -> directory.walk().filter { it.extension == "rs" }.toList() }
        .flatMap { file -> literal.findAll(file.readText()).map { it.groupValues[1] }.toList() }
        .filter { it.isNotEmpty() }
        .map { it.replace(Regex("""\{[^}]*\}"""), "{}") }
        .toSet()

    @Test
    fun everyMessageTheCoreCanSendIsTranslatedOrKnownToBeInternal() {
        assertTrue(sources.all { it.isDirectory })
        val known = CoreMessages.translated.keys + CoreMessages.internal
        assertEquals("new messages in the Rust core need a translation or a place in CoreMessages.internal", emptySet<String>(), rustMessages() - known)
        assertEquals("CoreMessages lists messages the Rust core no longer sends", emptySet<String>(), known - rustMessages())
        assertTrue(CoreMessages.translated.keys.none { it in CoreMessages.internal })
    }

    @Test
    fun detailsFindTheirTranslationWithTheValuesInside() {
        assertEquals(CoreMessages.translated["the group {} already exists"] to listOf("Work / old"), CoreMessages.match("the group Work / old already exists"))
        assertEquals(CoreMessages.translated["device names have 1 to {} printable characters"] to listOf("40"), CoreMessages.match("device names have 1 to 40 printable characters"))
        assertEquals(CoreMessages.translated["This phone already holds a vault"] to emptyList<String>(), CoreMessages.match("This phone already holds a vault"))
        assertEquals("the case of the first letter does not matter", CoreMessages.translated["this is not a Tessera pairing link"] to emptyList<String>(), CoreMessages.match("This is not a Tessera pairing link"))
        assertEquals(CoreMessages.translated["unsupported TOTP algorithm"] to emptyList<String>(), CoreMessages.match("unsupported TOTP algorithm"))
        assertEquals(CoreMessages.translated["unsupported TOTP algorithm {}"] to listOf("SHA3"), CoreMessages.match("unsupported TOTP algorithm SHA3"))
        assertEquals(
            CoreMessages.translated["devices to update before the hidden space can change: {}"] to listOf("Pixel 7, Old laptop"),
            CoreMessages.match("devices to update before the hidden space can change: Pixel 7, Old laptop"),
        )
        assertNull(CoreMessages.match("the device key is not ML-DSA-87"))
        assertNull(CoreMessages.match("something nobody wrote"))
    }
}
