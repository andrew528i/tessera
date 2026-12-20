package dev.panzer.tessera.data

import android.app.Notification
import android.content.Context
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import androidx.core.app.NotificationManagerCompat
import dev.panzer.tessera.BuildConfig
import dev.panzer.tessera.TesseraApplication
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.tessera.parseNotification

class CodeListener : NotificationListenerService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onListenerConnected() {
        connected = true
        super.onListenerConnected()
    }

    override fun onListenerDisconnected() {
        connected = false
        super.onListenerDisconnected()
    }

    override fun onDestroy() {
        connected = false
        scope.cancel()
        super.onDestroy()
    }

    override fun onNotificationPosted(notification: StatusBarNotification?) {
        if (!BuildConfig.NOTIFICATION_CODES) return
        if (notification == null) return
        if (notification.packageName == packageName && notification.notification.channelId in OWN_CHANNELS) return
        if (!allowed(this)) return
        val extras = notification.notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val body = listOfNotNull(
            extras.getCharSequence(Notification.EXTRA_TEXT)?.toString(),
            extras.getCharSequence(Notification.EXTRA_BIG_TEXT)?.toString(),
            extras.getCharSequence(Notification.EXTRA_SUB_TEXT)?.toString(),
            extras.getCharSequenceArray(Notification.EXTRA_TEXT_LINES)?.joinToString("\n"),
        ).filter { it.isNotBlank() }.distinct().joinToString("\n")
        val substitute = extras.getCharSequence("android.substName")?.toString()?.trim().orEmpty()
            .ifEmpty { extras.getString("dev.panzer.tessera.TEST_APP")?.trim().orEmpty() }
        val app = substitute.ifEmpty { MatcherNames.label(this, notification.packageName) }
        if (!Seen.fresh(notification.key, title, body)) return
        scope.launch {
            receive(this@CodeListener, app, title, body)
        }
    }

    companion object {
        private const val RELAY_MILLIS = 8_000L
        private val OWN_CHANNELS = setOf("sms-codes", "codes-from-notifications")

        @Volatile
        var connected: Boolean = false

        fun allowed(context: Context): Boolean =
            NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName)

        suspend fun receive(
            context: Context,
            app: String,
            title: String,
            body: String,
            now: Long = System.currentTimeMillis(),
        ): SmsCode? {
            val parsed = parseNotification(app, title, body)
            val code = parsed.code ?: return null
            val service = parsed.service?.trim()?.takeIf(String::isNotEmpty) ?: app
            val sender = parsed.sender?.trim()?.takeIf(String::isNotEmpty) ?: service
            val stored = SmsCode(code, sender, now, app = service)
            SmsCodes.remember(stored)
            Diagnostics.log("codes", "a code arrived from ${service.take(64)}")
            val settings = TesseraApplication.of(context).settings.values.first()
            if (settings.smsNotification) CodeNotifications.show(context, stored)
            if (settings.smsRelay) {
                val vault = TesseraApplication.of(context).vault
                if (vault.isPaired()) {
                    val relayed = withTimeoutOrNull(RELAY_MILLIS) { runCatching { vault.relayCode(stored) } }
                    Diagnostics.log(
                        "codes",
                        if (relayed?.isSuccess == true) "relayed to the computers" else "stayed on this phone: ${relayed?.exceptionOrNull()?.let { it.message ?: it.javaClass.simpleName } ?: "the computers took too long"}",
                    )
                }
            }
            return stored
        }
    }
}

private object MatcherNames {
    fun label(context: Context, packageName: String): String {
        val fallback = packageName.split('.').lastOrNull()?.replaceFirstChar(Char::uppercase).orEmpty().ifEmpty { packageName }
        return runCatching { context.packageManager.getApplicationLabel(context.packageManager.getApplicationInfo(packageName, 0)).toString().trim() }
            .getOrNull()?.takeIf { it.isNotEmpty() } ?: fallback
    }
}

private object Seen {
    private const val KEEP_MILLIS = 60_000L
    private const val MAX = 24
    private val recent = LinkedHashMap<String, Long>()

    @Synchronized
    fun fresh(key: String?, title: String, body: String): Boolean {
        val now = System.currentTimeMillis()
        recent.entries.removeAll { now - it.value > KEEP_MILLIS }
        val id = "${key.orEmpty()}\n$title\n$body"
        if (recent.containsKey(id)) return false
        recent[id] = now
        while (recent.size > MAX) recent.remove(recent.keys.first())
        return true
    }
}
