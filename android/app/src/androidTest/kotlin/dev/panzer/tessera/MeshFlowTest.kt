package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Nearby
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.SyncState
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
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
        val states = java.util.Collections.synchronizedList(mutableListOf<SyncState>())
        val watching = launch(Dispatchers.Unconfined) { app.vault.sync.collect { states += it } }
        val before = app.vault.sync.value.last
        app.vault.syncSoon(0)
        withTimeout(20_000) { while (app.vault.sync.value.last == before) delay(100) }
        assertTrue("an automatic sync never shows itself", states.none { it.running })
        app.vault.syncNow(manual = true)
        assertTrue("a sync the user asked for shows that it runs", states.any { it.running })
        assertFalse(app.vault.sync.value.running)
        watching.cancel()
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

            val moved = spare.serve(host)
            val announcement = Nearby(context)
            try {
                val listed = app.vault.devices().single { it.name == "Spare phone" }
                val started = System.currentTimeMillis()
                assertNull("in the background a phone that does not announce itself is not dialled at all", app.vault.reach(listOf(listed), listed = false))
                assertTrue("looking around takes seconds, not connection timeouts", System.currentTimeMillis() - started < 5_000)
                announcement.announce(spare.fingerprint(), Addresses.split(moved)!!.second)
                assertFalse("the phone has not heard of the new address yet", moved in listed.addresses)
                val later = "Found nearby ${System.nanoTime()}"
                spare.create(Kind.LOGIN, listOf(FieldValue("title", later, false)), null)
                val found = app.vault.reach(listOf(listed)) ?: error("the spare phone was not found nearby")
                assertEquals(listOf(listed.fingerprint), found.reached)
                app.vault.reload()
                assertTrue("the change comes over the address found by key", app.vault.entries.value.any { it.title == later })
                assertTrue("the new address is learned for next time", moved in app.vault.devices().single { it.name == "Spare phone" }.addresses)
                val online = app.vault.reachable(app.vault.devices(), app.vault.nearby.find(setOf(listed.fingerprint)))
                assertEquals(moved.substringAfterLast(':'), online[listed.fingerprint]?.substringAfterLast(':'))
            } finally {
                announcement.withdraw()
                spare.stopServing()
            }

            val github = app.vault.entries.value.first { it.title == "GitHub" }
            app.vault.markUsed(github.id)
            withTimeout(10_000) { while (app.vault.entries.value.first { it.id == github.id }.used == null) delay(100) }
            assertTrue(spare.sync(listOf(target)).received >= 1u)
            assertNotNull("a use on this phone reaches the other one", spare.entries().first { it.id == github.id }.used)

            spare.keepGenerated("made-on-the-spare", "shop.example.com", null, "spare@shop", null)
            assertTrue(spare.sync(listOf(target)).sent >= 1u)
            app.vault.reload()
            val arrived = app.generated.items.value.firstOrNull { it.password == "made-on-the-spare" } ?: error("a password generated on the other phone is not in the history")
            assertEquals("shop.example.com", arrived.domain)
            assertEquals("spare@shop", arrived.username)
            val mine = app.vault.keepGenerated("made-on-this-phone", null, "org.example.app", null)
            spare.sync(listOf(target))
            assertTrue("a password generated here reaches the other phone", spare.generated().any { it.password == "made-on-this-phone" && it.packageName == "org.example.app" })
            app.vault.forgetGenerated(mine)
            spare.sync(listOf(target))
            assertTrue("deleting it here deletes it there", spare.generated().none { it.password == "made-on-this-phone" })

            val added = app.vault.devices().single { it.name == "Spare phone" }
            assertFalse(added.desktop)
            app.vault.removeDevice(added.fingerprint)
            val refused = spare.sync(listOf(target))
            assertEquals(0u, refused.peers)
            assertEquals("a device added a moment ago takes a refusal for a delay", listOf("this phone") to emptyList<String>(), refused.waiting to refused.failures)
        } finally {
            spare.lock()
            directory.deleteRecursively()
        }
    }
}
