package dev.panzer.tessera

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NotificationHelperTest {
    @Test
    fun post() {
        val arguments = InstrumentationRegistry.getArguments()
        val app = arguments.getString("app")
        val title = arguments.getString("title")
        val text = arguments.getString("text")
        assumeTrue("posts a notification only when asked through instrumentation arguments", app != null && title != null && text != null)
        val id = arguments.getString("id")?.toIntOrNull() ?: 8299
        TestNotifications.post(InstrumentationRegistry.getInstrumentation().targetContext, app!!, title!!, text!!, id)
    }
}
