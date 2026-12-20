package dev.panzer.tessera

import org.junit.Assert.assertEquals
import org.junit.Test

class FlavorTest {
    @Test
    fun codesFromNotificationsFollowTheStoreFlavor() {
        assertEquals(BuildConfig.FLAVOR == "full", BuildConfig.NOTIFICATION_CODES)
        assertEquals(BuildConfig.FLAVOR == "full", BuildConfig.SMS)
    }
}
