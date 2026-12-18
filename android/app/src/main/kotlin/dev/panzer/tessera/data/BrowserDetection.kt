package dev.panzer.tessera.data

import android.content.Context
import android.content.pm.PackageManager

/** Browsers whose saved passwords can be exported on Android. These names mirror the core browser list. */
object BrowserDetection {
    data class Browser(val id: String, val packages: List<String>)

    val BROWSERS: List<Browser> = listOf(
        Browser("chrome", listOf("com.android.chrome", "com.chrome.beta", "com.chrome.dev", "com.chrome.canary", "org.chromium.chrome", "com.google.android.apps.chrome")),
        Browser("firefox", listOf("org.mozilla.firefox", "org.mozilla.firefox_beta", "org.mozilla.fenix")),
        Browser("brave", listOf("com.brave.browser", "com.brave.browser_beta", "com.brave.browser_nightly")),
        Browser("samsung-internet", listOf("com.sec.android.app.sbrowser", "com.sec.android.app.sbrowser.beta")),
        Browser("edge", listOf("com.microsoft.emmx", "com.microsoft.emmx.beta", "com.microsoft.emmx.canary", "com.microsoft.emmx.dev")),
        Browser("opera", listOf("com.opera.browser", "com.opera.browser.beta")),
        Browser("vivaldi", listOf("com.vivaldi.browser", "com.vivaldi.browser.snapshot", "com.vivaldi.browser.sopranos")),
        Browser("duckduckgo", listOf("com.duckduckgo.mobile.android", "com.duckduckgo.mobile.android.debug")),
        Browser("vanadium", listOf("app.vanadium.browser")),
    )

    val browserIds: Set<String> = BROWSERS.map { it.id }.toSet()

    fun isBrowserId(id: String): Boolean = id in browserIds

    fun detect(packages: Set<String>): List<String> =
        BROWSERS.filter { browser -> browser.packages.any { it in packages } }.map { it.id }

    fun installedIds(context: Context): List<String> {
        overrideForTests?.let { return detect(it) }
        val manager = context.packageManager
        val installed = BROWSERS.flatMap { it.packages }.filter { isInstalled(manager, it) }.toSet()
        return detect(installed)
    }

    /** First installed package for this browser, choosing the stable package before beta/nightly variants. */
    fun installedPackage(context: Context, browserId: String): String? {
        overrideForTests?.let { packages -> return preferredPackage(browserId, packages) }
        val browser = BROWSERS.firstOrNull { it.id == browserId } ?: return null
        val manager = context.packageManager
        return browser.packages.firstOrNull { isInstalled(manager, it) }
    }

    fun preferredPackage(browserId: String, packages: Set<String>): String? {
        val browser = BROWSERS.firstOrNull { it.id == browserId } ?: return null
        return browser.packages.firstOrNull { it in packages }
    }

    private fun isInstalled(manager: PackageManager, packageName: String): Boolean = try {
        manager.getPackageInfo(packageName, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    /** Lets instrumentation tests show the source list with chosen browsers installed or with none. */
    @Volatile
    var overrideForTests: Set<String>? = null
}
