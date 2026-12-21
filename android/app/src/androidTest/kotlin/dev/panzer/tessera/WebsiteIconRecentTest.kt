package dev.panzer.tessera

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import java.io.ByteArrayOutputStream
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind
import uniffi.tessera.WebsiteIconStore

@RunWith(AndroidJUnit4::class)
class WebsiteIconRecentTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val app = context.applicationContext as TesseraApplication
    private val compose = createAndroidComposeRule<MainActivity>()
    private val password = "correct horse battery"

    @get:Rule
    val rule = compose

    private fun freshVault() {
        runBlocking {
            if (app.vault.stage.value != Stage.Unpaired) runCatching { app.reset(password) }.onFailure { app.resetUnlocked() }
            app.settings.setSetupSeen(SETUP_VERSION)
            app.settings.setWebsiteIcons(true)
            app.vault.createVault(password, "Icon phone")
            app.vault.enter()
        }
        instrumentation.runOnMainSync {
            app.filters.query.value = ""
            app.filters.group.value = ALL_GROUPS
            app.filters.tag.value = null
        }
    }

    private fun leaveClean() {
        WebsiteIcons.onRetry = null
        runBlocking { runCatching { app.reset(password) } }
        runBlocking { runCatching { app.settings.setSetupSeen(0) } }
    }

    @Test
    fun openingDetailsAsksTheCoreToRetryAPoorIcon() {
        freshVault()
        try {
            val host = "retry-details.example"
            runBlocking {
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Retry details", false),
                        FieldValue("username", "me@example.com", false),
                        FieldValue("password", "test-secret-1", true),
                        FieldValue("urls", "https://$host", false),
                    ),
                    null,
                )
            }
            WebsiteIcons.clear(context)
            val directory = File(context.cacheDir, "website-icons").apply { mkdirs() }
            val bitmap = Bitmap.createBitmap(192, 192, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(30, 60, 90)) }
            File(directory, "$host.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            File(directory, "$host.quality").writeText("""{"source":"well-known","pixels":16,"opaque":false,"vector":false}""")
            File(directory, "$host.retry").writeText(System.currentTimeMillis().toString())
            val seen = java.util.Collections.synchronizedList(mutableListOf<String>())
            WebsiteIcons.onRetry = { seen += it }
            compose.waitForIdle()
            compose.waitUntil(20_000) {
                compose.onAllNodes(hasTestTag("entry:Retry details"), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithTag("entry:Retry details").performClick()
            compose.waitUntil(20_000) { seen.contains(host) }
            assertEquals(listOf(host), seen.toList())
        } finally {
            leaveClean()
        }
    }

    @Test
    fun anIconSharedThroughTheVaultShowsWithoutFetching() {
        freshVault()
        try {
            val host = "shared-icon.example"
            runBlocking {
                app.vault.create(
                    Kind.LOGIN,
                    listOf(
                        FieldValue("title", "Shared icon", false),
                        FieldValue("username", "me@example.com", false),
                        FieldValue("password", "test-secret-1", true),
                        FieldValue("urls", "https://$host", false),
                    ),
                    null,
                )
            }
            val bitmap = Bitmap.createBitmap(192, 192, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(88, 204, 2)) }
            val bytes = ByteArrayOutputStream().use { out ->
                bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
                out.toByteArray()
            }
            val quality = """{"source":"manifest","pixels":192,"opaque":true,"vector":false}"""
            assertNotNull(runBlocking { app.vault.rememberWebsiteIcon(host, bytes, quality) })
            WebsiteIcons.clear(context)
            val shown = runBlocking { WebsiteIcons.load(app, "https://$host", fetch = false) }
            assertNotNull("the icon shared through sync is shown on this device", shown)
            val store = WebsiteIconStore(File(context.cacheDir, "website-icons").path, "Tessera test")
            assertEquals(256u, store.score(host))
        } finally {
            leaveClean()
        }
    }
}
