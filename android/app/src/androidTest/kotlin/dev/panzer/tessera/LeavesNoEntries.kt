package dev.panzer.tessera

import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import dev.panzer.tessera.data.Stage
import kotlinx.coroutines.runBlocking
import org.junit.rules.ExternalResource

class LeavesNoEntries : ExternalResource() {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private var kept: Set<String>? = null

    override fun before() {
        kept = runBlocking { if (unlock()) ids() else null }
    }

    override fun after() {
        val context = InstrumentationRegistry.getInstrumentation().context.packageName
        device.executeShellCommand("am force-stop $context")
        val kept = kept ?: return
        runBlocking {
            val unlocked = unlock()
            app.vault.clearLockedNotice()
            if (!unlocked) return@runBlocking
            app.vault.reload()
            ids().filter { it !in kept }.forEach { id -> runCatching { app.vault.purge(id) } }
        }
    }

    private suspend fun ids(): Set<String> = (app.vault.entries.value.map { it.id } + app.vault.trashed().map { it.id }).toSet()

    private suspend fun unlock(): Boolean {
        val password = password ?: return false
        if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link ?: return false, "Emulator")
        if (app.vault.stage.value != Stage.Unlocked) {
            app.vault.unlock(password)
            app.vault.enter()
        }
        return true
    }
}
