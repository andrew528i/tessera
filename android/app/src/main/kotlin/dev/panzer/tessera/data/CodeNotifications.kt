package dev.panzer.tessera.data

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.widget.Toast
import dev.panzer.tessera.R

object CodeNotifications {
    private const val CHANNEL = "sms-codes"
    private const val CODE = "code"
    private const val SENDER = "sender"
    private const val ID = "id"
    private const val VISIBLE_MILLIS = 2 * 60_000L

    fun cancel(context: Context, code: String) {
        context.getSystemService(NotificationManager::class.java).cancel(code.hashCode())
    }

    fun allowed(context: Context): Boolean =
        context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED &&
            context.getSystemService(NotificationManager::class.java).areNotificationsEnabled()

    fun show(context: Context, code: SmsCode) {
        if (!allowed(context)) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Codes from SMS", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Lets you copy a verification code as soon as it arrives"
                setSound(null, null)
                enableVibration(false)
                lockscreenVisibility = Notification.VISIBILITY_PRIVATE
            },
        )
        val id = code.code.hashCode()
        val copy = PendingIntent.getBroadcast(
            context,
            id,
            Intent(context, CopyCodeReceiver::class.java).putExtra(CODE, code.code).putExtra(SENDER, code.sender).putExtra(ID, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val title = "Code from ${code.sender}"
        val notification = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_autofill)
            .setContentTitle(title)
            .setContentText("Tap to copy it")
            .setCategory(Notification.CATEGORY_STATUS)
            .setContentIntent(copy)
            .addAction(Notification.Action.Builder(null, "Copy", copy).build())
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setTimeoutAfter(VISIBLE_MILLIS)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(
                Notification.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_autofill).setContentTitle("Code from SMS").build(),
            )
            .build()
        manager.notify(id, notification)
    }

    class CopyCodeReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val code = intent.getStringExtra(CODE) ?: return
            Clipboard.copy(context, code, sensitive = true)
            SmsCodes.markUsed(code)
            context.getSystemService(NotificationManager::class.java).cancel(intent.getIntExtra(ID, 0))
            Toast.makeText(context, "Code from ${intent.getStringExtra(SENDER).orEmpty()} copied", Toast.LENGTH_SHORT).show()
        }
    }
}
