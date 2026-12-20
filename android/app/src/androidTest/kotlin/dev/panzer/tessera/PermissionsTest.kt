package dev.panzer.tessera

import android.Manifest
import android.app.NotificationManager
import android.content.pm.PackageManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.CodeListener
import dev.panzer.tessera.data.CodeNotifications
import dev.panzer.tessera.data.Permissions
import dev.panzer.tessera.data.SmsCode
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PermissionsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val app = context.applicationContext as TesseraApplication
    private val full = BuildConfig.FLAVOR == "full"

    @Test
    fun aPermissionThisAndroidDoesNotKnowIsNeverAskedFor() {
        assertEquals(emptyList<String>(), Permissions.missing(context, "android.permission.NOT_A_REAL_PERMISSION"))
    }

    @Test
    fun aKnownPermissionThatIsNotGrantedIsAskedFor() {
        val revoked = Manifest.permission.CAMERA
        instrumentation.uiAutomation.revokeRuntimePermission(context.packageName, revoked)
        assertEquals(listOf(revoked), Permissions.missing(context, revoked, "android.permission.NOT_A_REAL_PERMISSION"))
    }

    @Test
    fun theNotificationListenerAndSmsExistOnlyInTheFullBuild() {
        val info = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.PackageInfoFlags.of(
                (PackageManager.GET_SERVICES or PackageManager.GET_PERMISSIONS or PackageManager.MATCH_DISABLED_COMPONENTS).toLong(),
            ),
        )
        val listener = info.services.orEmpty().any { it.name == CodeListener::class.java.name }
        val sms = info.requestedPermissions.orEmpty().contains(Manifest.permission.RECEIVE_SMS)
        assertEquals(full, listener)
        assertEquals(full, sms)
        assertEquals(full, BuildConfig.NOTIFICATION_CODES)
        assertEquals(full, BuildConfig.SMS)
    }

    @Test
    fun theMailCodeNotificationIsOnlyPostedInTheFullBuild() {
        instrumentation.uiAutomation.grantRuntimePermission(context.packageName, Manifest.permission.POST_NOTIFICATIONS)
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.cancelAll()
        try {
            CodeNotifications.show(app, SmsCode("734250", "Zoom", System.currentTimeMillis(), app = "Gmail"))
            val title = app.getString(R.string.sms_code_from, "Gmail")
            val deadline = System.currentTimeMillis() + 5_000
            while (manager.activeNotifications.none { it.notification.extras.getString(android.app.Notification.EXTRA_TITLE) == title } &&
                System.currentTimeMillis() < deadline) {
                Thread.sleep(100)
            }
            val posted = manager.activeNotifications.any { it.notification.extras.getString(android.app.Notification.EXTRA_TITLE) == title }
            assertEquals(full, posted)
        } finally {
            manager.cancelAll()
        }
    }
}
