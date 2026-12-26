package dev.panzer.tessera

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.SystemClock
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.AutofillIndex
import dev.panzer.tessera.data.Background
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.DEFAULT_LOCK_AFTER
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.GeneratedPasswords
import dev.panzer.tessera.data.LockedSaves
import dev.panzer.tessera.data.ORDINARY_SPACE
import dev.panzer.tessera.data.Settings
import dev.panzer.tessera.data.Vault
import dev.panzer.tessera.data.minutes
import dev.panzer.tessera.ui.ListFilters
import dev.panzer.tessera.ui.Opening
import dev.panzer.tessera.ui.screens.EditDrafts
import uniffi.tessera.LockAfter
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class TesseraApplication : Application() {
    lateinit var settings: Settings
        private set
    lateinit var vault: Vault
        private set
    lateinit var biometric: Biometric
        private set
    lateinit var index: AutofillIndex
        private set
    lateinit var background: Background
        private set
    lateinit var generated: GeneratedPasswords
        private set
    lateinit var locked: LockedSaves
        private set
    val filters = ListFilters()
    var expectingReturn = false
    var pendingRoute: String? = null
    private val hiddenRoutes = mutableMapOf<String, String>()
    private var chosen: Opening? = null
    private var leftAt = 0L
    internal var clock: () -> Long = SystemClock::elapsedRealtime
    internal val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    @Volatile
    private var lockMode: LockAfter = DEFAULT_LOCK_AFTER

    override fun onCreate() {
        super.onCreate()
        Diagnostics.start(this)
        settings = Settings(this)
        index = AutofillIndex(this)
        generated = GeneratedPasswords(this)
        locked = LockedSaves(this)
        vault = Vault(this, settings, index, generated, locked)
        vault.clock = { clock() }
        vault.spaceOpened = filters::opened
        vault.vaultLeft = ::forgetVault
        biometric = Biometric(this)
        background = Background(this, settings, vault)
        background.start(scope)
        scope.launch {
            settings.values.collect {
                lockMode = it.lockAfter
                vault.setLockAfter(it.lockAfter)
            }
        }
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) {
                filters.shown(clock(), lockMode.minutes?.let { it * 60_000L } ?: 0L)
                if (vault.isPaired()) {
                    val host = Addresses.wifi(this@TesseraApplication)
                    scope.launch { val _ = runCatching { if (host != null) vault.serve(host) else vault.stopServing() } }
                }
            }

            override fun onStop(owner: LifecycleOwner) {
                filters.hidden(clock())
                scope.launch { val _ = runCatching { vault.stopServing() } }
            }
        })
        registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    screenOff()
                }
            },
            IntentFilter(Intent.ACTION_SCREEN_OFF),
        )
        registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    val packageName = intent.data?.schemeSpecificPart ?: return
                    vault.refreshApp(packageName)
                }
            },
            IntentFilter().apply {
                addAction(Intent.ACTION_PACKAGE_ADDED)
                addAction(Intent.ACTION_PACKAGE_REPLACED)
                addAction(Intent.ACTION_PACKAGE_CHANGED)
                addDataScheme("package")
            },
            Context.RECEIVER_NOT_EXPORTED,
        )
    }

    fun touched() {
        vault.noteUse()
    }

    private fun order(): LockAfter = vault.lockAfter

    internal fun screenOff() {
        vault.event(screenOff = true)
    }

    fun left() {
        if (expectingReturn) leftAt = clock() else vault.event(left = true)
    }

    fun returned() {
        if (expectingReturn && leftAt > 0 && clock() - leftAt > RETURN_GRACE_MILLIS) vault.event(left = true)
        vault.event(opened = true)
        if (vault.isUiUnlocked()) vault.noteUse()
        expectingReturn = false
        leftAt = 0
    }

    fun comeBack(space: String, route: String) {
        if (space == ORDINARY_SPACE) pendingRoute = route else hiddenRoutes[space] = route
    }

    fun awaited(space: String): String? = if (space == ORDINARY_SPACE) pendingRoute else hiddenRoutes[space]

    fun arrived(space: String) {
        if (space == ORDINARY_SPACE) pendingRoute = null else hiddenRoutes.remove(space)
    }

    fun choose(id: String) {
        chosen = Opening("item/$id", vault.space)
    }

    fun takeChosen(): Opening? = chosen.also { chosen = null }

    private fun forgetVault() {
        EditDrafts.clear()
        pendingRoute = null
        hiddenRoutes.clear()
        chosen = null
    }

    suspend fun reset(password: String) = withContext(NonCancellable) {
        vault.reset(password)
        biometric.disable()
    }

    suspend fun resetUnlocked() = withContext(NonCancellable) {
        vault.resetUnlocked()
        biometric.disable()
    }

    suspend fun resetWithSecret(secret: ByteArray) = withContext(NonCancellable) {
        vault.resetWithSecret(secret)
        biometric.disable()
    }

    companion object {
        private const val RETURN_GRACE_MILLIS = 30_000L

        fun of(context: Context): TesseraApplication = context.applicationContext as TesseraApplication
    }
}
