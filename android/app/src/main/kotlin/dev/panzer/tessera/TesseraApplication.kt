package dev.panzer.tessera

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import dev.panzer.tessera.data.Addresses
import dev.panzer.tessera.data.AutofillIndex
import dev.panzer.tessera.data.Background
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.DEFAULT_AUTO_LOCK
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.GeneratedPasswords
import dev.panzer.tessera.data.LockedSaves
import dev.panzer.tessera.data.Settings
import dev.panzer.tessera.data.Vault
import dev.panzer.tessera.ui.ListFilters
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
    private var leftAt = 0L
    internal var clock: () -> Long = SystemClock::elapsedRealtime

    private val handler = Handler(Looper.getMainLooper())
    private val lockLater = Runnable { vault.lock() }
    internal val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    @Volatile
    private var autoLockMillis = DEFAULT_AUTO_LOCK * 60_000L
    private var foreground = false

    override fun onCreate() {
        super.onCreate()
        Diagnostics.start(this)
        settings = Settings(this)
        index = AutofillIndex(this)
        generated = GeneratedPasswords(this)
        locked = LockedSaves(this)
        vault = Vault(this, settings, index, generated, locked)
        biometric = Biometric(this)
        background = Background(this, settings, vault)
        background.start(scope)
        scope.launch { settings.values.collect { autoLockMillis = it.autoLockMinutes * 60_000L } }
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) {
                foreground = true
                filters.shown(clock(), autoLockMillis)
                lockWhenIdle()
                if (vault.isPaired()) {
                    val host = Addresses.wifi(this@TesseraApplication)
                    scope.launch { val _ = runCatching { if (host != null) vault.serve(host) else vault.stopServing() } }
                }
            }

            override fun onStop(owner: LifecycleOwner) {
                foreground = false
                filters.hidden(clock())
                lockWhenIdle()
                scope.launch { val _ = runCatching { vault.stopServing() } }
            }
        })
        registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    vault.lock()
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
        if (foreground) lockWhenIdle()
    }
    private fun lockWhenIdle() {
        handler.removeCallbacks(lockLater)
        handler.postDelayed(lockLater, autoLockMillis)
    }

    fun left() {
        if (expectingReturn) leftAt = SystemClock.elapsedRealtime() else vault.gate()
    }

    fun returned() {
        if (expectingReturn && leftAt > 0 && SystemClock.elapsedRealtime() - leftAt > RETURN_GRACE_MILLIS) vault.gate()
        expectingReturn = false
        leftAt = 0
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
