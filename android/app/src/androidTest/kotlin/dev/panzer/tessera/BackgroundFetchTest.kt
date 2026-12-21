package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.ListenableWorker
import androidx.work.NetworkType
import androidx.work.WorkManager
import androidx.work.testing.TestListenableWorkerBuilder
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.Background
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.FetchWorker
import dev.panzer.tessera.data.Stage
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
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
class BackgroundFetchTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val app = context.applicationContext as TesseraApplication

    private suspend fun paired(password: String, link: String) {
        if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link, "Emulator")
        if (app.vault.stage.value != Stage.Unlocked) {
            app.vault.unlock(password)
            app.vault.enter()
        }
    }

    @Test
    fun changesMadeElsewhereArriveWhileLockedAndShowAfterUnlock() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)

        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        val phone = laptop.inviteHost(invite.link)
        laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
        app.vault.syncNow()
        app.vault.lock()
        laptop.unlock(password)
        val hub = laptop.peers().single { it.desktop }
        val target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
        val title = "Made elsewhere ${System.nanoTime()}"
        laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false), FieldValue("password", "elsewhere", true)), null)
        assertTrue(laptop.sync(listOf(target)).sent >= 1u)
        laptop.lock()

        val worker = TestListenableWorkerBuilder<FetchWorker>(context).build()
        assertEquals(ListenableWorker.Result.success(), worker.doWork())
        assertEquals(Stage.Locked, app.vault.stage.value)
        assertEquals(0, app.background.run())

        app.vault.unlock(password)
        assertTrue(app.vault.entries.value.any { it.title == title })
        app.vault.lock()

        app.settings.setBackgroundSync(false)
        try {
            laptop.unlock(password)
            val second = "$title, second"
            laptop.create(Kind.LOGIN, listOf(FieldValue("title", second, false)), null)
            laptop.sync(listOf(target))
            laptop.lock()
            assertEquals(0, app.background.run())
            app.vault.unlock(password)
            assertFalse(app.vault.entries.value.any { it.title == second })
            app.vault.lock()
        } finally {
            app.settings.setBackgroundSync(true)
            directory.deleteRecursively()
        }
    }

    @Test
    fun openingTheAppCatchesUpAfterAFewMinutesAndNotMoreOften() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            val target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "Opened later ${System.nanoTime()}"
            laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
            assertTrue(laptop.sync(listOf(target)).sent >= 1u)
            laptop.lock()

            app.settings.setLastFetch(0)
            app.background.foreground()
            withTimeout(30_000) { while (app.settings.values.first().lastFetch == 0L) delay(100) }
            app.vault.unlock(password)
            assertTrue("the change arrives without unlocking first", app.vault.entries.value.any { it.title == title })
            app.vault.lock()

            laptop.unlock(password)
            val later = "$title, later"
            laptop.create(Kind.LOGIN, listOf(FieldValue("title", later, false)), null)
            laptop.sync(listOf(target))
            laptop.lock()
            val fresh = System.currentTimeMillis()
            app.settings.setLastFetch(fresh)
            app.background.foreground()
            delay(3_000)
            assertEquals("a fresh fetch is not repeated when the app opens", fresh, app.settings.values.first().lastFetch)
            app.vault.unlock(password)
            assertFalse(app.vault.entries.value.any { it.title == later })
            app.vault.lock()
        } finally {
            runCatching { laptop.lock() }
            directory.deleteRecursively()
        }
    }

    @Test
    fun withoutPushTheBackgroundFetchStillDeliversChanges() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            val target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "No push ${System.nanoTime()}"
            laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
            assertTrue(laptop.sync(listOf(target)).sent >= 1u)
            laptop.lock()

            val background = Background(context, app.settings, app.vault, pushAvailable = false)
            val pushLogs = { Diagnostics.records().count { it.message.contains("push token") || it.message.contains("Firebase") } }
            val before = pushLogs()
            assertTrue("the fetch delivers the change", background.run() >= 1)
            val after = app.settings.values.first()
            assertTrue("the background fetch updates the last sync time", after.lastSync > 0L && System.currentTimeMillis() - after.lastSync < 60_000L)
            assertEquals("no Firebase is touched", before, pushLogs())
            app.vault.unlock(password)
            assertTrue(app.vault.entries.value.any { it.title == title })
            app.vault.lock()
        } finally {
            runCatching { laptop.lock() }
            directory.deleteRecursively()
        }
    }

    @Test
    fun thePeriodicFetchRunsOnAnyNetwork() = runBlocking {
        assumeTrue("needs a test hub, run make check", arguments.getString("link") != null && arguments.getString("password") != null)
        app.settings.setBackgroundSync(true)
        val manager = WorkManager.getInstance(context)
        var found: androidx.work.WorkInfo? = null
        withTimeout(15_000) {
            while (found == null) {
                found = withContext(Dispatchers.IO) { manager.getWorkInfosForUniqueWork(Background.PERIODIC).get() }
                    .firstOrNull { !it.state.isFinished }
                if (found == null) delay(100)
            }
        }
        assertEquals("the periodic fetch is not limited to unmetered networks", NetworkType.CONNECTED, found!!.constraints.requiredNetworkType)
    }
}
