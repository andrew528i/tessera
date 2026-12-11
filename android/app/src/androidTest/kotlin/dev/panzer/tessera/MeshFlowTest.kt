package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Stage
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Target
import uniffi.tessera.Tessera

@RunWith(AndroidJUnit4::class)
class MeshFlowTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val app = context.applicationContext as TesseraApplication

    @Test
    fun thisPhoneAddsANewDeviceThatSyncsWithoutAnyComputer() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
        if (app.vault.stage.value != Stage.Unlocked) {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
        app.vault.syncNow()
        val host = Addresses.wifi(context) ?: "127.0.0.1"
        val invite = app.vault.invite(host, "Spare phone")
        val phone = app.vault.devices().single { it.`this` }

        val directory = File(context.cacheDir, "spare-phone").apply { deleteRecursively() }
        val spare = Tessera(directory.path)
        try {
            val inviter = spare.inviteHost(invite.link)
            assertEquals(phone.fingerprint, inviter.fingerprint)
            val target = Target(inviter.fingerprint, "this phone", Addresses.resolve(inviter.address)!!)
            spare.pair(invite.link, "Spare 11", target.address)
            spare.unlock(password!!)
            assertTrue("everything comes from the phone", spare.entries().any { it.title == "GitHub" })
            val names = spare.peers().map { it.name }
            assertTrue(names.toString(), "Spare phone" in names && phone.name in names)

            val title = "From the spare ${System.nanoTime()}"
            spare.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
            assertTrue(spare.sync(listOf(target)).sent >= 1u)
            app.vault.reload()
            assertTrue(app.vault.entries.value.any { it.title == title })

            val added = app.vault.devices().single { it.name == "Spare phone" }
            assertFalse(added.desktop)
            app.vault.removeDevice(added.fingerprint)
            val refused = spare.sync(listOf(target))
            assertEquals(0u, refused.peers)
            assertTrue(refused.failures.joinToString(), refused.failures.single().contains("does not know"))
        } finally {
            spare.lock()
            directory.deleteRecursively()
        }
    }
}
