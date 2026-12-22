package dev.panzer.tessera.data

import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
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

class Background(
    private val context: Context,
    private val settings: Settings,
    private val vault: Vault,
    internal val pushAvailable: Boolean = pushConfigured(context),
    private val link: () -> Link = { linkOf(context) },
    private val registerPush: suspend (String) -> Unit = { vault.registerPush(it) },
) {
    private val running = Mutex()
    private val work get() = WorkManager.getInstance(context)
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
            if (vault.isPaired()) runCatching { registerPush(token) }.onFailure { Diagnostics.log("background", "no push token: ${it.message}") }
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

    fun foreground() {
        if (!::scope.isInitialized) return
        scope.launch {
            runCatching { run(foreground = true) }
                .onFailure { Diagnostics.log("background", "foreground fetch failed", it) }
        }
    }

    suspend fun run(foreground: Boolean = false): Int = running.withLock {
        if (!vault.isPaired()) return 0
        val current = settings.values.first()
        if (!current.backgroundSync) {
            registerPush("")
            return 0
        }
        pushToken()?.let { registerPush(it) }
        if (foreground && System.currentTimeMillis() - current.lastFetch < CATCH_UP_MILLIS) return 0
        val state = link()
        if (state != Link.Unmetered) {
            Diagnostics.logAnySpace("background", "fetch skipped: ${state.name.lowercase()}")
            return 0
        }
        val changes = vault.fetch()
        Diagnostics.logAnySpace("background", "fetched $changes changes")
        changes
    }

    private suspend fun pushToken(): String? {
        val current = settings.values.first()
        if (current.pushToken.isNotEmpty()) return current.pushToken
        val now = System.currentTimeMillis()
        if (!pushAvailable || now - current.pushTried < PUSH_RETRY_MILLIS) return null
        settings.setPushTried(now)
        withTimeoutOrNull(PUSH_WAIT_MILLIS) {
            runCatching { FirebaseMessaging.getInstance().register().await() }
                .onFailure { Diagnostics.log("background", "no push token: ${it.message}") }
        }
        return settings.values.first().pushToken.ifEmpty { null }
    }

    companion object {
        internal const val PERIODIC = "fetch-periodic"
        internal const val SOON = "fetch-soon"
        private const val PERIOD_HOURS = 3L
        private const val PUSH_RETRY_MILLIS = 24 * 60 * 60_000L
        private const val PUSH_WAIT_MILLIS = 10_000L
    }
}

private const val CATCH_UP_MILLIS = 3 * 60_000L

enum class Link { Offline, Roaming, Metered, Unmetered }

internal fun linkOf(context: Context): Link {
    val manager = context.getSystemService(ConnectivityManager::class.java) ?: return Link.Offline
    val network = manager.activeNetwork ?: return Link.Offline
    val capabilities = manager.getNetworkCapabilities(network) ?: return Link.Offline
    return linkOf(
        roaming = !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_ROAMING),
        metered = !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED),
    )
}

internal fun linkOf(roaming: Boolean, metered: Boolean): Link = when {
    roaming -> Link.Roaming
    metered -> Link.Metered
    else -> Link.Unmetered
}

internal fun pushConfigured(context: Context): Boolean =
    BuildConfig.FIREBASE_APP.isNotEmpty() && runCatching {
        val info = context.packageManager.getPackageInfo("com.google.android.gms", PackageManager.PackageInfoFlags.of(0))
        info.applicationInfo?.enabled == true
    }.getOrDefault(false)

class FetchWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        runCatching { TesseraApplication.of(applicationContext).background.run() }
            .onFailure { Diagnostics.log("background", "fetch failed: ${it.message ?: it.javaClass.simpleName}") }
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
