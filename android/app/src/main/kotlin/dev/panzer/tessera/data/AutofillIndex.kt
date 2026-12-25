package dev.panzer.tessera.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import uniffi.tessera.Entry
import uniffi.tessera.EntryPasskey
import uniffi.tessera.GroupInfo
import uniffi.tessera.Kind
import uniffi.tessera.Tag

class AutofillIndex(context: Context) {
    private val sealed = SealedFile(context, "autofill-index.bin", "tessera.autofill-index")

    private class Stored(val entries: List<Pair<Entry, String?>>, val groups: List<Pair<String, String>>)

    fun save(entries: List<Entry>, groups: List<GroupInfo>, endings: Map<String, String>) {
        val list = JSONArray()
        entries.filter { (it.kind == Kind.LOGIN || it.kind == Kind.CARD) && it.trashed == null }.forEach { entry ->
            list.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("kind", entry.kind.name)
                    .put("ending", endings[entry.id] ?: JSONObject.NULL)
                    .put("title", entry.title)
                    .put("username", entry.username ?: JSONObject.NULL)
                    .put("urls", JSONArray(entry.urls))
                    .put("group", entry.groupId ?: JSONObject.NULL)
                    .put("totp", entry.hasTotp)
                    .put("tags", JSONArray(entry.tags.map { it.name }))
                    .put("used", entry.used?.toLong() ?: JSONObject.NULL)
                    .put(
                        "passkeys",
                        JSONArray(
                            entry.passkeys.map {
                                JSONObject()
                                    .put("rp", it.rp)
                                    .put("id", it.credentialId)
                                    .put("name", it.userName)
                                    .put("discoverable", it.discoverable)
                                    .put("added", it.added.toLong())
                                    .put("updated", it.updated)
                                    .put("label", it.label)
                                    .put("used", it.used?.toLong() ?: JSONObject.NULL)
                            },
                        ),
                    ),
            )
        }
        val known = JSONArray()
        groups.forEach { group -> known.put(JSONObject().put("id", group.id).put("name", group.name)) }
        sealed.write(JSONObject().put("entries", list).put("groups", known).toString())
    }

    fun load(): List<Entry> = read().entries.map { it.first }.filter { it.kind == Kind.LOGIN }

    fun cards(): List<Pair<Entry, String?>> = read().entries.filter { it.first.kind == Kind.CARD }

    fun groups(): List<GroupInfo> {
        val stored = read()
        return stored.groups.map { (id, name) -> GroupInfo(id, name, stored.entries.count { it.first.groupId == id }.toUInt()) }
    }

    private fun read(): Stored {
        val text = sealed.read() ?: return Stored(emptyList(), emptyList())
        return runCatching {
            val body = text.trim()
            val list = if (body.startsWith("[")) JSONArray(body) else JSONObject(body).getJSONArray("entries")
            val known = if (body.startsWith("[")) JSONArray() else JSONObject(body).optJSONArray("groups") ?: JSONArray()
            val groups = (0 until known.length()).map { index ->
                val group = known.getJSONObject(index)
                group.getString("id") to group.getString("name")
            }
            val names = groups.toMap()
            val entries = (0 until list.length()).map { index ->
                val item = list.getJSONObject(index)
                val urls = item.getJSONArray("urls")
                val tags = item.optJSONArray("tags") ?: JSONArray()
                val stored = item.optJSONArray("passkeys") ?: JSONArray().also { list -> item.optJSONObject("passkey")?.let { list.put(it) } }
                val passkeys = (0 until stored.length()).map { index ->
                    val it = stored.getJSONObject(index)
                    EntryPasskey(
                        it.getString("rp"),
                        it.getString("id"),
                        it.optString("name"),
                        it.optBoolean("discoverable", true),
                        it.optLong("added").toULong(),
                        it.optBoolean("updated"),
                        it.optString("label"),
                        it.takeIf { it.has("used") && !it.isNull("used") }?.getLong("used")?.toULong(),
                    )
                }
                val group = item.optString("group").takeIf { !item.isNull("group") && it.isNotEmpty() }
                Entry(
                    id = item.getString("id"),
                    kind = Kind.entries.firstOrNull { it.name == item.optString("kind") } ?: Kind.LOGIN,
                    title = item.getString("title"),
                    username = item.optString("username").takeIf { !item.isNull("username") },
                    urls = (0 until urls.length()).map { urls.getString(it) },
                    groupId = group,
                    groupName = group?.let { names[it] },
                    hasPassword = true,
                    hasTotp = item.optBoolean("totp"),
                    totpPeriod = null,
                    attachments = 0u,
                    modified = 0u,
                    trashed = null,
                    used = item.takeIf { it.has("used") && !it.isNull("used") }?.getLong("used")?.toULong(),
                    tags = (0 until tags.length()).mapNotNull { index -> Tag.entries.firstOrNull { it.name == tags.getString(index) } },
                    passkey = passkeys.firstOrNull(),
                    passkeys = passkeys,
                ) to item.optString("ending").takeIf { !item.isNull("ending") && it.isNotEmpty() }
            }
            Stored(entries, groups)
        }.getOrDefault(Stored(emptyList(), emptyList()))
    }

    fun clear() = sealed.clear()
}
