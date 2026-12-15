package dev.panzer.tessera.data

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import dev.panzer.tessera.TesseraApplication

class PushService : FirebaseMessagingService() {
    override fun onRegistered(installationId: String) {
        TesseraApplication.of(this).background.tokenChanged(installationId)
    }

    override fun onMessageReceived(message: RemoteMessage) {
        if (message.data[EVENT] == CHANGED) TesseraApplication.of(this).background.fetchSoon()
    }

    private companion object {
        const val EVENT = "event"
        const val CHANGED = "changed"
    }
}
