package dev.panzer.tessera

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Bundle

object TestNotifications {
    private const val CHANNEL = "wave-5-codes"

    fun post(context: Context, app: String, title: String, text: String, id: Int) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Test codes", NotificationManager.IMPORTANCE_DEFAULT),
        )
        val extras = Bundle().apply {
            putCharSequence("android.substName", app)
            putString("dev.panzer.tessera.TEST_APP", app)
        }
        val notification = Notification.Builder(context, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .addExtras(extras)
            .build()
        manager.notify(id, notification)
    }

    fun cancel(context: Context, id: Int) {
        context.getSystemService(NotificationManager::class.java).cancel(id)
    }
}
