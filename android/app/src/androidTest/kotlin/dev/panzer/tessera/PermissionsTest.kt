package dev.panzer.tessera

import android.Manifest
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.Permissions
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PermissionsTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun aPermissionThisAndroidDoesNotKnowIsNeverAskedFor() {
        assertEquals(emptyList<String>(), Permissions.missing(context, "android.permission.NOT_A_REAL_PERMISSION"))
    }

    @Test
    fun aKnownPermissionThatIsNotGrantedIsAskedFor() {
        val revoked = Manifest.permission.CAMERA
        InstrumentationRegistry.getInstrumentation().uiAutomation.revokeRuntimePermission(context.packageName, revoked)
        assertEquals(listOf(revoked), Permissions.missing(context, revoked, "android.permission.NOT_A_REAL_PERMISSION"))
    }
}
