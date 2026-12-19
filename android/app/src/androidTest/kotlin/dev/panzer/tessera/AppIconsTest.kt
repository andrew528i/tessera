package dev.panzer.tessera

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.ColorDrawable
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.panzer.tessera.data.AppIcons
import dev.panzer.tessera.data.Apps
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.MainActivity
import dev.panzer.tessera.ui.components.ALL_GROUPS
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class AppIconsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val link = InstrumentationRegistry.getArguments().getString("link")
    private val password = InstrumentationRegistry.getArguments().getString("password")
    private val compose = createAndroidComposeRule<MainActivity>()

    private var setupSeen = 0

    private val unlocked = object : ExternalResource() {
        override fun before() {
            assumeTrue("needs a test hub, run make check", link != null && password != null)
            runBlocking {
                setupSeen = app.settings.values.first().setupSeen
                app.settings.setSetupSeen(SETUP_VERSION)
                if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
                if (app.vault.stage.value != Stage.Unlocked) {
                    app.vault.unlock(password!!)
                    app.vault.enter()
                }
            }
            instrumentation.runOnMainSync {
                app.filters.query.value = ""
                app.filters.group.value = ALL_GROUPS
                app.filters.tag.value = null
            }
        }

        override fun after() {
            runBlocking { app.settings.setSetupSeen(setupSeen) }
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(ServiceOff()).around(unlocked).around(LeavesNoEntries()).around(compose)

    private fun SemanticsNodeInteractionsProvider.exists(tag: String) =
        onAllNodes(hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(tag: String, millis: Long = 15_000) {
        try {
            compose.waitUntil(millis) { compose.exists(tag) }
        } catch (timeout: ComposeTimeoutException) {
            throw AssertionError("\"$tag\" did not appear, the screen shows:\n" + compose.onRoot().printToString(), timeout)
        }
    }

    private fun text(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().let { node ->
        node.config[androidx.compose.ui.semantics.SemanticsProperties.Text].joinToString("") { it.text }
    }

    private fun createLogin(title: String, packageName: String): String = runBlocking {
        app.vault.create(
            Kind.LOGIN,
            listOf(
                FieldValue("title", title, false),
                FieldValue("username", "me@example.com", false),
                FieldValue("password", "secret-1", true),
                FieldValue("urls", "androidapp://$packageName", false),
            ),
            null,
        )
    }

    private fun open(title: String) {
        waitFor("entry:$title")
        compose.onNodeWithTag("entry:$title").performClick()
        waitFor("title")
    }

    @Test
    fun detailsShowTheInstalledAppNameAndIconAndRememberThem() {
        val packageName = app.packageName
        val label = app.packageManager.getApplicationLabel(app.packageManager.getApplicationInfo(packageName, 0)).toString().trim()
        createLogin("Installed app login", packageName)
        open("Installed app login")
        compose.onNodeWithTag("appName:$packageName", useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        compose.waitUntil(15_000) { text("appName:$packageName") == label }
        compose.waitUntil(15_000) {
            compose.onAllNodes(hasTestTag("tileIcon") and hasAnyAncestor(hasTestTag("appIcon:$packageName")), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("appPackage:$packageName", useUnmergedTree = true).assertIsDisplayed()
        compose.waitUntil(15_000) { runBlocking { app.vault.app(packageName)?.name == label && app.vault.app(packageName)?.icon != null } }
        val stored = runBlocking { app.vault.app(packageName) }!!
        assertNotNull("the app icon is stored as a tile", stored.icon)
        assertTrue("the icon is a PNG tile", stored.icon!!.size > 8 && stored.icon!![0] == 0x89.toByte())
        val storedBitmap = BitmapFactory.decodeByteArray(stored.icon, 0, stored.icon!!.size)
        assertEquals("stored app tiles share the rounded tile shape", 0, Color.alpha(storedBitmap.getPixel(0, 0)))
        assertEquals(255, Color.alpha(storedBitmap.getPixel(storedBitmap.width / 2, storedBitmap.height / 2)))
        val resolved = runBlocking { Apps.resolve(instrumentation.targetContext, packageName, app.vault) }
        val resolvedBitmap = resolved.icon?.asAndroidBitmap()
        assertNotNull(resolvedBitmap)
        assertEquals("rendered app icons are clipped to the rounded tile shape", 0, Color.alpha(resolvedBitmap!!.getPixel(0, 0)))
        assertEquals(255, Color.alpha(resolvedBitmap.getPixel(resolvedBitmap.width / 2, resolvedBitmap.height / 2)))
    }

    @Test
    fun aMissingAppShowsTheStoredNameAndIcon() {
        val packageName = "com.slack"
        val icon = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888).also { bitmap ->
            Canvas(bitmap).apply {
                drawColor(Color.rgb(74, 21, 75))
                drawRect(12f, 12f, 52f, 52f, Paint().apply { color = Color.WHITE })
            }
        }
        val bytes = ByteArrayOutputStream().use { out ->
            icon.compress(Bitmap.CompressFormat.PNG, 100, out)
            out.toByteArray()
        }
        runBlocking { app.vault.rememberApp(packageName, "Slack", bytes) }
        createLogin("Slack login", packageName)
        open("Slack login")
        compose.onNodeWithTag("appName:$packageName", useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        compose.waitUntil(15_000) { text("appName:$packageName") == "Slack" }
        assertTrue("the package stays a secondary line", text("appPackage:$packageName") == packageName)
        compose.waitUntil(15_000) {
            compose.onAllNodes(hasTestTag("tileIcon") and hasAnyAncestor(hasTestTag("appIcon:$packageName")), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun aMissingAppWithoutStoredDataGetsAFriendlyNameAndALetterTile() {
        val packageName = "com.example.notes"
        createLogin("Notes app login", packageName)
        open("Notes app login")
        compose.onNodeWithTag("appName:$packageName", useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        compose.waitUntil(15_000) { text("appName:$packageName") == "Example" }
        assertTrue("the bare package is not the main text", text("appName:$packageName") != packageName)
        assertTrue(
            "no icon falls back to the letter tile",
            compose.onAllNodes(hasTestTag("tileIcon") and hasAnyAncestor(hasTestTag("appIcon:$packageName")), useUnmergedTree = true)
                .fetchSemanticsNodes().isEmpty(),
        )
        compose.onNode(hasText("E") and hasAnyAncestor(hasTestTag("appIcon:$packageName")), useUnmergedTree = true).assertExists()
    }

    @Test
    fun anOldEntryGetsTheInstalledAppStoredOnUnlockWithoutEdits() {
        val packageName = "com.android.systemui"
        val label = app.packageManager.getApplicationLabel(app.packageManager.getApplicationInfo(packageName, 0)).toString().trim()
        assertNull(runBlocking { app.vault.app(packageName) })
        val id = createLogin("Old app login", packageName)
        compose.runOnUiThread { app.vault.lock() }
        runBlocking {
            app.vault.unlock(password!!)
            app.vault.enter()
        }
        compose.waitUntil(15_000) {
            runBlocking { app.vault.app(packageName)?.let { it.name == label && it.icon != null } == true }
        }
        assertTrue(runBlocking { app.vault.entries.value.any { it.id == id && it.title == "Old app login" } })
        open("Old app login")
        compose.onNodeWithTag("appName:$packageName", useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        compose.waitUntil(15_000) { text("appName:$packageName") == label }
        compose.waitUntil(15_000) {
            compose.onAllNodes(hasTestTag("tileIcon") and hasAnyAncestor(hasTestTag("appIcon:$packageName")), useUnmergedTree = true)
                .fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun markBitmap(size: Int, color: Int, fraction: Float): Bitmap {
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val half = size * fraction / 2f
        val center = size / 2f
        canvas.drawRect(center - half, center - half, center + half, center + half, Paint().apply { this.color = color })
        return bitmap
    }

    @Test
    fun adaptiveIconLayersAreComposedWithAndWithoutMonochrome() {
        val context = instrumentation.targetContext
        val background = ColorDrawable(Color.WHITE)
        val foreground = BitmapDrawable(context.resources, markBitmap(96, Color.BLUE, 0.3f))
        val full = AppIcons.composeLayers(background, foreground, null, 96)
        assertEquals(Color.BLUE, full.getPixel(48, 48))
        assertEquals(Color.WHITE, full.getPixel(4, 4))

        val transparent = ColorDrawable(Color.TRANSPARENT)
        val monochrome = BitmapDrawable(context.resources, markBitmap(96, Color.BLACK, 0.3f))
        val mono = AppIcons.composeLayers(background, transparent, monochrome, 96)
        assertEquals(Color.WHITE, mono.getPixel(4, 4))
        val center = mono.getPixel(48, 48)
        assertTrue("the monochrome fallback is drawn", Color.alpha(center) > 200)
        assertTrue("the monochrome fallback contrasts with a light background", Color.red(center) < 80)

        val artwork = BitmapDrawable(context.resources, markBitmap(96, Color.RED, 0.5f))
        val backgroundOnly = AppIcons.composeLayers(artwork, transparent, null, 96)
        assertEquals("background artwork survives an empty foreground", Color.RED, backgroundOnly.getPixel(48, 48))
    }

    @Test
    fun installedVanadiumIconCarriesItsArtwork() {
        val packageName = "app.vanadium.browser"
        val context = instrumentation.targetContext
        val installed = runCatching { context.packageManager.getApplicationInfo(packageName, 0) }.isSuccess
        assumeTrue("Vanadium is not installed on this emulator", installed)
        val icon = runBlocking { AppIcons.load(context, packageName, 128) }
        assertNotNull("an installed Vanadium tile is rendered", icon)
        val bitmap = icon!!
        assertEquals(128, bitmap.width)
        assertEquals(255, Color.alpha(bitmap.getPixel(64, 64)))
        assertEquals("the tile corners are rounded", 0, Color.alpha(bitmap.getPixel(0, 0)))
        val colors = mutableSetOf<Int>()
        for (y in 0 until bitmap.height) for (x in 0 until bitmap.width) {
            val pixel = bitmap.getPixel(x, y)
            if (Color.alpha(pixel) == 255) colors.add(pixel)
        }
        assertTrue("the icon keeps its artwork, not a blank tile", colors.size > 4)
    }
}
