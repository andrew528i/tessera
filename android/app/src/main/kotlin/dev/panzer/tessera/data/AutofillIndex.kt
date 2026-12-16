package dev.panzer.tessera.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import uniffi.tessera.Entry
import uniffi.tessera.EntryPasskey
import uniffi.tessera.Kind
import uniffi.tessera.Tag

class AutofillIndex(context: Context) {
    private val sealed = SealedFile(context, "autofill-index.bin", "tessera.autofill-index")

    fun save(entries: List<Entry>, endings: Map<String, String>) {
        val json = JSONArray()
        entries.filter { (it.kind == Kind.LOGIN || it.kind == Kind.CARD) && it.trashed == null }.forEach { entry ->
            json.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("kind", entry.kind.name)
                    .put("ending", endings[entry.id] ?: JSONObject.NULL)
                    .put("title", entry.title)
                    .put("username", entry.username ?: JSONObject.NULL)
                    .put("urls", JSONArray(entry.urls))
                    .put("totp", entry.hasTotp)
                    .put("tags", JSONArray(entry.tags.map { it.name }))
                    .put("used", entry.used?.toLong() ?: JSONObject.NULL)
                    .put(
                        "passkey",
                        entry.passkey?.let { JSONObject().put("rp", it.rp).put("id", it.credentialId).put("name", it.userName) } ?: JSONObject.NULL,
                    ),
            )
        }
        sealed.write(json.toString())
    }

    fun load(): List<Entry> = read().map { it.first }.filter { it.kind == Kind.LOGIN }

    fun cards(): List<Pair<Entry, String?>> = read().filter { it.first.kind == Kind.CARD }

    private fun read(): List<Pair<Entry, String?>> {
        val text = sealed.read() ?: return emptyList()
        return runCatching {
            val json = JSONArray(text)
            (0 until json.length()).map { index ->
                val item = json.getJSONObject(index)
                val urls = item.getJSONArray("urls")
                val tags = item.optJSONArray("tags") ?: JSONArray()
                val passkey = item.optJSONObject("passkey")
                Entry(
                    id = item.getString("id"),
                    kind = Kind.entries.firstOrNull { it.name == item.optString("kind") } ?: Kind.LOGIN,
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
                    tags = (0 until tags.length()).mapNotNull { index -> Tag.entries.firstOrNull { it.name == tags.getString(index) } },
                    passkey = passkey?.let { EntryPasskey(it.getString("rp"), it.getString("id"), it.optString("name")) },
                ) to item.optString("ending").takeIf { !item.isNull("ending") && it.isNotEmpty() }
            }
        }.getOrDefault(emptyList())
    }

    fun clear() = sealed.clear()
}
