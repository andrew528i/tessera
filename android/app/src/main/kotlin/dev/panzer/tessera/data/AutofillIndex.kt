package dev.panzer.tessera.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import uniffi.tessera.Entry
import uniffi.tessera.Kind

class AutofillIndex(context: Context) {
    private val sealed = SealedFile(context, "autofill-index.bin", "tessera.autofill-index")

    fun save(entries: List<Entry>) {
        val json = JSONArray()
        entries.filter { it.kind == Kind.LOGIN && it.trashed == null }.forEach { entry ->
            json.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("title", entry.title)
                    .put("username", entry.username ?: JSONObject.NULL)
                    .put("urls", JSONArray(entry.urls))
                    .put("totp", entry.hasTotp)
                    .put("used", entry.used?.toLong() ?: JSONObject.NULL),
            )
        }
        sealed.write(json.toString())
    }

    fun load(): List<Entry> {
        val text = sealed.read() ?: return emptyList()
        return runCatching {
            val json = JSONArray(text)
            (0 until json.length()).map { index ->
                val item = json.getJSONObject(index)
                val urls = item.getJSONArray("urls")
                Entry(
                    id = item.getString("id"),
                    kind = Kind.LOGIN,
                    title = item.getString("title"),
                    username = item.optString("username").takeIf { !item.isNull("username") },
                    urls = (0 until urls.length()).map { urls.getString(it) },
                    groupId = null,
                    groupName = null,
                    hasPassword = true,
                    hasTotp = item.optBoolean("totp"),
                    totpPeriod = null,
                    attachments = 0u,
                    modified = 0u,
                    trashed = null,
                    used = item.takeIf { it.has("used") && !it.isNull("used") }?.getLong("used")?.toULong(),
                )
            }
        }.getOrDefault(emptyList())
    }

    fun clear() = sealed.clear()
}
