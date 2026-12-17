package dev.panzer.tessera

import dev.panzer.tessera.data.BrowserDetection
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class BrowserDetectionTest {
    @Test
    fun fakeInstalledPackagesBecomeTheInstalledBrowserIdsInCatalogOrder() {
        val packages = setOf(
            "com.example.feed",
            "app.vanadium.browser",
            "com.android.chrome",
            "com.brave.browser",
            "org.mozilla.firefox",
            "com.sec.android.app.sbrowser",
        )
        assertEquals(
            listOf("chrome", "firefox", "brave", "samsung-internet", "vanadium"),
            BrowserDetection.detect(packages),
        )
    }

    @Test
    fun everyCatalogBrowserHasNamedPackagesAndNoOtherPackagesAreDetected() {
        assertTrue(BrowserDetection.BROWSERS.all { it.packages.isNotEmpty() })
        assertEquals(emptyList<String>(), BrowserDetection.detect(setOf("com.example.notes", "com.android.settings")))
        assertEquals(listOf("duckduckgo"), BrowserDetection.detect(setOf("com.duckduckgo.mobile.android.debug")))
        assertEquals(listOf("edge"), BrowserDetection.detect(setOf("com.microsoft.emmx.canary")))
        assertEquals(listOf("opera", "vivaldi"), BrowserDetection.detect(setOf("com.opera.browser.beta", "com.vivaldi.browser.snapshot")))
    }
}
