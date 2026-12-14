package dev.panzer.tessera.data

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.provider.Telephony
import dev.panzer.tessera.TesseraApplication
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

class SmsReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) return
        val messages = Telephony.Sms.Intents.getMessagesFromIntent(intent)?.filterNotNull().orEmpty()
        val bodies = messages
            .groupBy { it.originatingAddress?.trim().orEmpty() }
            .map { (sender, parts) -> sender to parts.joinToString("") { it.messageBody.orEmpty() } }
        if (bodies.isEmpty()) return
        val pending = goAsync()
        scope.launch {
            try {
                bodies.forEach { (sender, body) -> receive(context, sender, body) }
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        private const val RELAY_MILLIS = 8_000L
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

        fun allowed(context: Context): Boolean =
            context.checkSelfPermission(Manifest.permission.RECEIVE_SMS) == PackageManager.PERMISSION_GRANTED

        suspend fun receive(context: Context, sender: String, body: String, now: Long = System.currentTimeMillis()): SmsCode? {
            val app = TesseraApplication.of(context)
            val settings = app.settings.values.first()
            if (!settings.smsCodes) return null
            val extracted = SmsCodes.extract(body)
            Diagnostics.log("sms", "from=${sender.take(64)} length=${body.length} code=${extracted?.let { "${it.length} digits" } ?: "none"}")
            val code = SmsCode(extracted ?: return null, sender.ifBlank { "SMS" }.take(64), now)
            SmsCodes.remember(code)
            if (settings.smsNotification) CodeNotifications.show(context, code)
            if (settings.smsRelay && app.vault.isPaired()) {
                val relayed = withTimeoutOrNull(RELAY_MILLIS) { runCatching { app.vault.relayCode(code) } }
                Diagnostics.log("sms", if (relayed?.isSuccess == true) "relayed to the computers" else "stayed on this phone: ${relayed?.exceptionOrNull()?.let { it.message ?: it.javaClass.simpleName } ?: "the computers took too long"}")
            }
            return code
        }
    }
}
