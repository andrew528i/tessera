package dev.panzer.tessera.data

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri

enum class BrowserAutofillState { On, Off, Unknown }

data class BrowserAutofillStatus(
    val id: String,
    val name: String,
    val state: BrowserAutofillState,
    val packageName: String,
    val needsSetting: Boolean,
) {
    val needsAttention: Boolean get() = state == BrowserAutofillState.Off || (state == BrowserAutofillState.Unknown && needsSetting)
}

object BrowserAutofill {
    internal const val PROVIDER_SUFFIX = ".AutofillThirdPartyModeContentProvider"
    internal const val COLUMN = "autofill_third_party_state"
    private const val PATH = "autofill_third_party_mode"

    data class Product(val id: String, val name: String, val packages: List<String>, val needsSetting: Boolean)

    val PRODUCTS = listOf(
        Product("chrome", "Chrome", listOf("com.android.chrome", "com.chrome.beta", "com.chrome.dev", "com.chrome.canary", "com.google.android.apps.chrome", "org.chromium.chrome"), true),
        Product("brave", "Brave", listOf("com.brave.browser", "com.brave.browser_beta", "com.brave.browser_nightly"), true),
        Product("vivaldi", "Vivaldi", listOf("com.vivaldi.browser", "com.vivaldi.browser.snapshot", "com.vivaldi.browser.sopranos"), true),
        Product("edge", "Edge", listOf("com.microsoft.emmx", "com.microsoft.emmx.beta", "com.microsoft.emmx.canary", "com.microsoft.emmx.dev"), false),
        Product("samsung-internet", "Samsung Internet", listOf("com.sec.android.app.sbrowser", "com.sec.android.app.sbrowser.beta"), false),
    )

    fun readState(resolver: ContentResolver, packageName: String): BrowserAutofillState {
        val uri = Uri.Builder()
            .scheme(ContentResolver.SCHEME_CONTENT)
            .authority(packageName + PROVIDER_SUFFIX)
            .path(PATH)
            .build()
        return try {
            resolver.query(uri, arrayOf(COLUMN), null, null, null)?.use { cursor ->
                if (!cursor.moveToFirst()) return BrowserAutofillState.Unknown
                val index = cursor.getColumnIndex(COLUMN)
                if (index < 0 || cursor.isNull(index)) BrowserAutofillState.Unknown
                else if (cursor.getInt(index) != 0) BrowserAutofillState.On else BrowserAutofillState.Off
            } ?: BrowserAutofillState.Unknown
        } catch (_: Exception) {
            BrowserAutofillState.Unknown
        }
    }

    fun inspect(
        context: Context,
        products: List<Product> = PRODUCTS,
        installed: (String) -> Boolean = { isInstalled(context.packageManager, it) },
        read: (String) -> BrowserAutofillState = { readState(context.contentResolver, it) },
    ): List<BrowserAutofillStatus> = products.mapNotNull { product ->
        val present = product.packages.filter(installed)
        if (present.isEmpty()) return@mapNotNull null
        val states = present.map { it to read(it) }
        val off = states.firstOrNull { it.second == BrowserAutofillState.Off }
        val unknown = states.firstOrNull { it.second == BrowserAutofillState.Unknown }
        val state: BrowserAutofillState
        val chosen: String
        when {
            states.all { it.second == BrowserAutofillState.On } -> {
                state = BrowserAutofillState.On
                chosen = present.first()
            }
            off != null -> {
                state = BrowserAutofillState.Off
                chosen = off.first
            }
            else -> {
                state = BrowserAutofillState.Unknown
                chosen = unknown?.first ?: present.first()
            }
        }
        BrowserAutofillStatus(product.id, product.name, state, chosen, product.needsSetting)
    }

    @Volatile
    var overrideForTests: List<BrowserAutofillStatus>? = null

    fun statuses(context: Context): List<BrowserAutofillStatus> = overrideForTests ?: inspect(context)

    fun attention(context: Context, statuses: List<BrowserAutofillStatus>): BrowserAutofillStatus? {
        val needing = statuses.filter { it.needsAttention }
        if (needing.isEmpty()) return null
        val default = defaultBrowserPackage(context)
        return needing.firstOrNull { status -> PRODUCTS.firstOrNull { it.id == status.id }?.packages?.contains(default) == true } ?: needing.first()
    }

    fun settingsIntent(context: Context, status: BrowserAutofillStatus): Intent? {
        val intent = Intent(Intent.ACTION_APPLICATION_PREFERENCES)
            .addCategory(Intent.CATEGORY_DEFAULT)
            .addCategory(Intent.CATEGORY_APP_BROWSER)
            .addCategory(Intent.CATEGORY_PREFERENCE)
            .setPackage(status.packageName)
        return if (runCatching { intent.resolveActivity(context.packageManager) }.getOrNull() != null) intent else null
    }

    private fun defaultBrowserPackage(context: Context): String? = runCatching {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com"))
        context.packageManager.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName
    }.getOrNull()

    private fun isInstalled(manager: PackageManager, packageName: String): Boolean = try {
        manager.getPackageInfo(packageName, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }
}
