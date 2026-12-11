package dev.panzer.tessera

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Handler
import android.os.Looper
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import dev.panzer.tessera.data.AutofillIndex
import dev.panzer.tessera.data.Background
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.DEFAULT_AUTO_LOCK
import dev.panzer.tessera.data.GeneratedPasswords
import dev.panzer.tessera.data.Settings
import dev.panzer.tessera.data.Vault
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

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

    private val handler = Handler(Looper.getMainLooper())
    private val lockLater = Runnable { vault.lock() }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    @Volatile
    private var autoLockMillis = DEFAULT_AUTO_LOCK * 60_000L

    override fun onCreate() {
        super.onCreate()
        settings = Settings(this)
        index = AutofillIndex(this)
        generated = GeneratedPasswords(this)
        vault = Vault(this, settings, index)
        biometric = Biometric(this)
        background = Background(this, settings, vault)
        background.start(scope)
        scope.launch { settings.values.collect { autoLockMillis = it.autoLockMinutes * 60_000L } }
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) {
                handler.removeCallbacks(lockLater)
            }

            override fun onStop(owner: LifecycleOwner) {
                handler.postDelayed(lockLater, autoLockMillis)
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
    }

    companion object {
        fun of(context: Context): TesseraApplication = context.applicationContext as TesseraApplication
    }
}
