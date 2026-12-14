package dev.panzer.tessera.data

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.google.android.gms.tasks.Task
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import dev.panzer.tessera.BuildConfig
import dev.panzer.tessera.TesseraApplication
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

class Background(private val context: Context, private val settings: Settings, private val vault: Vault) {
    private val running = Mutex()
    private val work get() = WorkManager.getInstance(context)
    private val pushAvailable = BuildConfig.FIREBASE_APP.isNotEmpty()
    private val home = Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).build()
    private lateinit var scope: CoroutineScope

    fun start(scope: CoroutineScope) {
        this.scope = scope
        if (pushAvailable && FirebaseApp.getApps(context).isEmpty()) {
            FirebaseApp.initializeApp(
                context,
                FirebaseOptions.Builder()
                    .setProjectId(BuildConfig.FIREBASE_PROJECT)
                    .setGcmSenderId(BuildConfig.FIREBASE_SENDER)
                    .setApplicationId(BuildConfig.FIREBASE_APP)
                    .setApiKey(BuildConfig.FIREBASE_KEY)
                    .build(),
            )
        }
        scope.launch {
            var started = false
            settings.values.map { it.backgroundSync }.distinctUntilChanged().collect { enabled ->
                if (enabled) {
                    work.enqueueUniquePeriodicWork(
                        PERIODIC,
                        ExistingPeriodicWorkPolicy.UPDATE,
                        PeriodicWorkRequestBuilder<FetchWorker>(PERIOD_HOURS, TimeUnit.HOURS).setConstraints(home).build(),
                    )
                    if (started) fetchSoon()
                } else {
                    work.cancelUniqueWork(PERIODIC)
                }
                started = true
            }
        }
    }

    fun tokenChanged(token: String) {
        scope.launch {
            settings.setPushToken(token)
            fetchSoon()
        }
    }

    fun fetchSoon() {
        work.enqueueUniqueWork(
            SOON,
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<FetchWorker>()
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .setConstraints(home)
                .build(),
        )
    }

    suspend fun run(): Int = running.withLock {
        if (!vault.isPaired()) return 0
        val enabled = settings.values.first().backgroundSync
        if (!enabled) {
            vault.registerPush("")
            return 0
        }
        pushToken()?.let { vault.registerPush(it) }
        vault.fetch()
    }

    private suspend fun pushToken(): String? {
        val current = settings.values.first()
        if (current.pushToken.isNotEmpty()) return current.pushToken
        val now = System.currentTimeMillis()
        if (!pushAvailable || now - current.pushTried < PUSH_RETRY_MILLIS) return null
        settings.setPushTried(now)
        val token = withTimeoutOrNull(PUSH_WAIT_MILLIS) {
            runCatching { FirebaseMessaging.getInstance().token.await() }
                .onFailure { Diagnostics.log("background", "no push token: ${it.message}") }
                .getOrNull()
        }
        token?.let { settings.setPushToken(it) }
        return token
    }

    private companion object {
        const val PERIODIC = "fetch-periodic"
        const val SOON = "fetch-soon"
        const val PERIOD_HOURS = 3L
        const val PUSH_RETRY_MILLIS = 24 * 60 * 60_000L
        const val PUSH_WAIT_MILLIS = 10_000L
    }
}

class FetchWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        runCatching { TesseraApplication.of(applicationContext).background.run() }
            .onSuccess { Diagnostics.log("background", "fetched $it changes") }
            .onFailure { Diagnostics.log("background", "fetch skipped: ${it.message ?: it.javaClass.simpleName}") }
        return Result.success()
    }
}

private suspend fun <T> Task<T>.await(): T = suspendCancellableCoroutine { continuation ->
    addOnCompleteListener { task ->
        if (task.isSuccessful) {
            continuation.resume(task.result)
        } else {
            continuation.resumeWithException(task.exception ?: IllegalStateException("Firebase did not answer"))
        }
    }
}
