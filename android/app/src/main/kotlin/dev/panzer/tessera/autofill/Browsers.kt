package dev.panzer.tessera.autofill

import android.content.Context
import dev.panzer.tessera.R
import org.json.JSONObject

object Browsers {
    @Volatile
    private var allowlist: String? = null

    @Volatile
    private var packages: Set<String>? = null

    fun allowlist(context: Context): String = allowlist
        ?: context.resources.openRawResource(R.raw.privileged_browsers).bufferedReader().use { it.readText() }.also { allowlist = it }

    fun isBrowser(context: Context, packageName: String?): Boolean {
        if (packageName == null) return false
        val known = packages ?: JSONObject(allowlist(context)).getJSONArray("apps").let { apps ->
            (0 until apps.length()).map { apps.getJSONObject(it).getJSONObject("info").getString("package_name") }.toSet()
        }.also { packages = it }
        return packageName in known
    }
}
