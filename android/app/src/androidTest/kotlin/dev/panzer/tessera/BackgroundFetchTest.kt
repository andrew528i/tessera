package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.ListenableWorker
import androidx.work.testing.TestListenableWorkerBuilder
import dev.panzer.tessera.data.FetchWorker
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
class BackgroundFetchTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val app = context.applicationContext as TesseraApplication

    @Test
    fun changesMadeElsewhereArriveWhileLockedAndShowAfterUnlock() = runBlocking {
        val link = arguments.getString("link")
        val other = arguments.getString("link3")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && other != null && password != null)

        if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
        app.vault.lock()

        val directory = File(context.cacheDir, "other-device").apply { deleteRecursively() }
        val laptop = Tessera(directory.path)
        val inviter = laptop.inviteHost(other!!)
        val target = Target(inviter.fingerprint, inviter.name, Addresses.resolve(inviter.address)!!)
        laptop.pair(other, "Other device", target.address)
        laptop.unlock(password!!)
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
}
