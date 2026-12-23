package dev.panzer.tessera

import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class OrientationTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun everyScreenStaysUpright() {
        val activities = context.packageManager
            .getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of((PackageManager.GET_ACTIVITIES or PackageManager.MATCH_DISABLED_COMPONENTS).toLong()))
            .activities
            .orEmpty()
            .filter { it.name.startsWith("${TesseraApplication::class.java.packageName}.") }
        assertEquals(6, activities.size)
        activities.forEach {
            assertEquals(it.name, ActivityInfo.SCREEN_ORIENTATION_PORTRAIT, it.screenOrientation)
        }
    }
}
