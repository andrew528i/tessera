package dev.panzer.tessera

import android.content.pm.PackageManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.pushConfigured
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PushConfiguredTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun pushIsConfiguredOnlyWithFirebaseAndVisiblePlayServices() {
        val playServices = runCatching {
            context.packageManager.getPackageInfo("com.google.android.gms", PackageManager.PackageInfoFlags.of(0)).applicationInfo?.enabled == true
        }.getOrDefault(false)
        assertEquals(BuildConfig.FIREBASE_APP.isNotEmpty() && playServices, pushConfigured(context))
        if (BuildConfig.FIREBASE_APP.isNotEmpty()) assertTrue("Play services are visible to the app", pushConfigured(context))
        else assertFalse(pushConfigured(context))
    }
}
