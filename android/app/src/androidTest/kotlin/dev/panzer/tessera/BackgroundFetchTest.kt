package dev.panzer.tessera

import androidx.test.core.app.ActivityScenario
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
import dev.panzer.tessera.data.Link
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.Target
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException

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
        quiet()
    }

    private suspend fun quiet() {
        var last = -1
        var stable = 0
        withTimeout(30_000) {
            while (stable < 4) {
                val count = Diagnostics.records().count { it.area == "sync" || it.area == "background" }
                if (count == last) stable++ else {
                    last = count
                    stable = 0
                }
                delay(250)
            }
        }
        while (app.vault.sync.value.running) delay(50)
    }

    private suspend fun forget(laptop: Tessera, target: Target, password: String, ids: List<String>) {
        runCatching { laptop.lock() }
        runCatching {
            laptop.unlock(password)
            for (id in ids) {
                runCatching { laptop.trash(id) }
                runCatching { laptop.purge(id) }
            }
            laptop.sync(listOf(target))
            laptop.lock()
        }
        runCatching {
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password)
                app.vault.enter()
            }
            for (id in ids) runCatching { app.vault.purge(id) }
            runCatching { app.vault.syncNow() }
        }
        app.vault.lock()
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
        var target: Target? = null
        val ids = mutableListOf<String>()
        val phone = laptop.inviteHost(invite.link)
        laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
        app.vault.syncNow()
        app.vault.lock()
        laptop.unlock(password)
        val hub = laptop.peers().single { it.desktop }
        target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
        val title = "Made elsewhere ${System.nanoTime()}"
        ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false), FieldValue("password", "elsewhere", true)), null)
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
            ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", second, false)), null)
            laptop.sync(listOf(target))
            laptop.lock()
            assertEquals(0, app.background.run())
            app.vault.unlock(password)
            assertFalse(app.vault.entries.value.any { it.title == second })
            app.vault.lock()
        } finally {
            app.settings.setBackgroundSync(true)
            forget(laptop, target!!, password, ids)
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
        var target: Target? = null
        val ids = mutableListOf<String>()
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "Opened later ${System.nanoTime()}"
            ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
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
            ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", later, false)), null)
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
            target?.let { forget(laptop, it, password, ids) }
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
        var target: Target? = null
        val ids = mutableListOf<String>()
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "No push ${System.nanoTime()}"
            ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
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
            target?.let { forget(laptop, it, password, ids) }
            directory.deleteRecursively()
        }
    }

    @Test
    fun thePeriodicFetchRunsOnAnyNetwork() = runBlocking {
        assumeTrue("needs a test hub, run make check", arguments.getString("link") != null && arguments.getString("password") != null)
        val previous = app.settings.values.first().backgroundSync
        app.settings.setBackgroundSync(true)
        try {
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
        } finally {
            app.settings.setBackgroundSync(previous)
        }
    }

    @Test
    fun aFailedCatchUpIsLoggedAndRetriedOnTheNextOpen() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val failures = { Diagnostics.records().count { it.message.contains("foreground fetch failed") } }
        val before = failures()
        app.vault.beforeSync = { throw TesseraException.Network("offline") }
        app.settings.setLastFetch(0)
        try {
            app.background.foreground()
            withTimeout(15_000) { while (failures() <= before) delay(100) }
            assertEquals("a failed fetch is not counted as a fetch", 0L, app.settings.values.first().lastFetch)
            app.vault.beforeSync = null
            app.background.foreground()
            withTimeout(30_000) { while (app.settings.values.first().lastFetch == 0L) delay(100) }
        } finally {
            app.vault.beforeSync = null
        }
    }

    @Test
    fun twoQuickOpensFetchOnlyOnce() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val gate = CompletableDeferred<Unit>()
        var calls = 0
        app.vault.beforeSync = { calls++; if (calls == 1) gate.await() }
        app.settings.setLastFetch(0)
        try {
            app.background.foreground()
            withTimeout(10_000) { while (calls == 0) delay(20) }
            app.background.foreground()
            delay(700)
            gate.complete(Unit)
            withTimeout(30_000) { while (app.settings.values.first().lastFetch == 0L) delay(100) }
            delay(300)
            assertEquals("the second open does not run another fetch", 1, calls)
        } finally {
            gate.complete(Unit)
            app.vault.beforeSync = null
        }
    }

    @Test
    fun onlyTheMainScreenStartsTheCatchUpNotAnAutofillSheet() = runBlocking<Unit> {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val failures = { Diagnostics.records().count { it.message.contains("foreground fetch failed") } }
        val before = failures()
        app.settings.setLastFetch(0)
        app.vault.beforeSync = { throw TesseraException.Network("offline") }
        try {
            val quick = ActivityScenario.launch(dev.panzer.tessera.quick.QuickActivity::class.java)
            delay(3_000)
            quick.close()
            delay(500)
            assertEquals("an autofill sheet does not start the catch-up", before, failures())
            ActivityScenario.launch(MainActivity::class.java).use {
                withTimeout(30_000) { while (failures() <= before) delay(100) }
            }
            assertTrue("opening the app starts the catch-up", failures() > before)
        } finally {
            app.vault.beforeSync = null
        }
    }

    @Test
    fun playServicesPushRegistrationStillHappens() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub and the Firebase build", link != null && password != null && BuildConfig.FIREBASE_APP.isNotEmpty())
        paired(password!!, link!!)
        app.settings.setPushToken("")
        app.settings.setPushTried(0)
        assertTrue("push is configured with Play services present", app.background.pushAvailable)
        app.background.run()
        withTimeout(20_000) { while (app.settings.values.first().pushToken.isEmpty()) delay(200) }
        assertTrue(app.settings.values.first().pushToken.isNotEmpty())
    }

    @Test
    fun aBackgroundFetchWaitsForAManualSyncAndKeepsItsState() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val gate = CompletableDeferred<Unit>()
        var calls = 0
        app.vault.beforeSync = { calls++; if (calls == 1) gate.await() }
        try {
            val manual = async { runCatching { app.vault.syncNow(manual = true) } }
            withTimeout(10_000) { while (!app.vault.sync.value.running) delay(20) }
            val fetched = async { runCatching { app.vault.fetch() } }
            delay(800)
            assertFalse("the background fetch waits for the manual sync", fetched.isCompleted)
            gate.complete(Unit)
            awaitAll(manual, fetched)
            assertFalse(app.vault.sync.value.running)
            assertNull(app.vault.sync.value.error)
            assertEquals(2, calls)
        } finally {
            gate.complete(Unit)
            app.vault.beforeSync = null
        }
    }

    @Test
    fun roamingSkipsTheBackgroundFetch() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        var target: Target? = null
        val ids = mutableListOf<String>()
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "Roaming ${System.nanoTime()}"
            ids += laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
            assertTrue(laptop.sync(listOf(target)).sent >= 1u)
            laptop.lock()

            app.settings.setLastFetch(0)
            val roaming = Background(context, app.settings, app.vault, pushAvailable = false, link = { Link.Roaming })
            assertEquals(0, roaming.run())
            assertEquals("a skipped fetch is not counted as a fetch", 0L, app.settings.values.first().lastFetch)
            withTimeout(5_000) { while (Diagnostics.records().none { it.message.contains("fetch skipped: roaming") }) delay(100) }
            app.vault.unlock(password)
            assertFalse("nothing arrives while roaming", app.vault.entries.value.any { it.title == title })
            app.vault.lock()
        } finally {
            target?.let { forget(laptop, it, password, ids) }
            directory.deleteRecursively()
        }
    }

    @Test
    fun meteredFetchBringsChangesButLeavesFilesForWifiOrOpening() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        var target: Target? = null
        val ids = mutableListOf<String>()
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val title = "Metered ${System.nanoTime()}"
            val id = laptop.create(Kind.LOGIN, listOf(FieldValue("title", title, false)), null)
            ids += id
            val file = laptop.attach(id, "codes.txt", "4f2a-91bc".toByteArray())
            assertTrue(laptop.sync(listOf(target)).sent >= 1u)
            laptop.lock()

            var calls = 0
            val metered = Background(context, app.settings, app.vault, pushAvailable = false, link = { Link.Metered })
            app.vault.beforeSync = { calls++ }
            try {
                assertTrue(metered.run() >= 1)
                assertEquals("one sync for the background fetch", 1, calls)
                app.vault.unlock(password)
                val loaded = app.vault.item(id)
                assertEquals(title, loaded.entry.title)
                val attachment = loaded.attachments.single { it.id == file }
                assertEquals("opening the file brings it", "4f2a-91bc", String(app.vault.attachment(id, attachment)))
                assertEquals("the file did not come with the metered fetch, opening it synced once more", 2, calls)
                app.vault.lock()
            } finally {
                app.vault.beforeSync = null
            }
        } finally {
            target?.let { forget(laptop, it, password, ids) }
            directory.deleteRecursively()
        }
    }

    @Test
    fun unmeteredFetchBringsFiles() = runBlocking {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        paired(password!!, link!!)
        val invite = app.vault.invite(Addresses.wifi(context) ?: "127.0.0.1", "Other device")
        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        var target: Target? = null
        val ids = mutableListOf<String>()
        try {
            val phone = laptop.inviteHost(invite.link)
            laptop.pair(invite.link, "Other device", Addresses.resolve(phone.address)!!)
            app.vault.syncNow()
            app.vault.lock()
            laptop.unlock(password)
            val hub = laptop.peers().single { it.desktop }
            target = Target(hub.fingerprint, hub.name, hub.addresses.firstNotNullOf { Addresses.resolve(it) })
            val id = laptop.create(Kind.LOGIN, listOf(FieldValue("title", "Unmetered ${System.nanoTime()}", false)), null)
            ids += id
            val file = laptop.attach(id, "codes.txt", "5e3b-a2cd".toByteArray())
            assertTrue(laptop.sync(listOf(target)).sent >= 1u)
            laptop.lock()

            val unmetered = Background(context, app.settings, app.vault, pushAvailable = false, link = { Link.Unmetered })
            assertTrue(unmetered.run() >= 1)
            app.vault.unlock(password)
            val attachment = app.vault.item(id).attachments.single { it.id == file }
            assertEquals("on Wi-Fi the file arrives with the changes", "5e3b-a2cd", String(app.vault.attachment(id, attachment)))
            app.vault.lock()
        } finally {
            target?.let { forget(laptop, it, password, ids) }
            directory.deleteRecursively()
        }
    }
}
