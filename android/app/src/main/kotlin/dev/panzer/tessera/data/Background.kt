package dev.panzer.tessera.data

import android.content.Context
import android.util.Log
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

class Background(private val context: Context, private val settings: Settings, private val vault: Vault) {
    private val running = Mutex()
    private val work get() = WorkManager.getInstance(context)
    private val pushAvailable = BuildConfig.FIREBASE_APP.isNotEmpty()
    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    fun start(scope: CoroutineScope) {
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
            settings.values.map { it.backgroundSync }.distinctUntilChanged().collect { enabled ->
                if (enabled) {
                    work.enqueueUniquePeriodicWork(
                        PERIODIC,
                        ExistingPeriodicWorkPolicy.KEEP,
                        PeriodicWorkRequestBuilder<FetchWorker>(1, TimeUnit.HOURS).setConstraints(online).build(),
                    )
                } else {
                    work.cancelUniqueWork(PERIODIC)
                }
                fetchSoon()
            }
        }
    }

    fun fetchSoon() {
        work.enqueueUniqueWork(
            SOON,
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<FetchWorker>()
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .setConstraints(online)
                .build(),
        )
    }

    suspend fun run(): Int = running.withLock {
        if (!vault.isPaired()) return 0
        val enabled = settings.values.first().backgroundSync
        register(if (enabled) token() else "")
        if (enabled) vault.fetch() else 0
    }

    private suspend fun token(): String? {
        if (!pushAvailable) return null
        return runCatching { FirebaseMessaging.getInstance().token.await() }
            .onFailure { Log.w(TAG, "no push token: ${it.message}") }
            .getOrNull()
    }

    private suspend fun register(token: String?) {
        if (token == null || token == settings.values.first().pushToken) return
        vault.registerPush(token)
        settings.setPushToken(token)
    }

    private companion object {
        const val TAG = "TesseraBackground"
        const val PERIODIC = "fetch-periodic"
        const val SOON = "fetch-soon"
    }
}

class FetchWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        runCatching { TesseraApplication.of(applicationContext).background.run() }
            .onFailure { Log.i(TAG, "background fetch skipped: ${describe(it)}") }
        return Result.success()
    }

    private companion object {
        const val TAG = "TesseraBackground"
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
