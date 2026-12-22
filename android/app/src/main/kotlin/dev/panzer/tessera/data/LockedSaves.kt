package dev.panzer.tessera.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import uniffi.tessera.Entry
import uniffi.tessera.Kind

data class LockedLogin(
    val record: String,
    val title: String,
    val username: String?,
    val password: String,
    val domain: String?,
    val packageName: String?,
    val url: String,
    val created: Long,
    val viaApp: Boolean = false,
    val held: Boolean = false,
)

class LockedSaves(context: Context) {
    private val sealed = SealedFile(context, "locked-saves.bin", "tessera.locked-saves")

    @Synchronized
    fun load(): List<LockedLogin> = read().first

    @Synchronized
    fun keep(draft: LockedLogin) {
        val (saves, resolved) = read()
        write((saves.filter { it.record != draft.record } + draft).take(MAX_ITEMS), resolved)
    }

    @Synchronized
    fun find(record: String): LockedLogin? = load().firstOrNull { it.record == record }

    @Synchronized
    fun resolved(record: String): String? = read().second[record]

    @Synchronized
    fun remove(records: Collection<String>, applied: Map<String, String>) {
        val (saves, previous) = read()
        val resolved = HashMap(previous)
        applied.forEach { (record, item) -> resolved[record] = item }
        val dropped = records.toSet()
        write(saves.filter { it.record !in dropped }, resolved)
    }

    fun entries(): List<Entry> = load().map { draft ->
        Entry(
            id = draft.record,
            kind = Kind.LOGIN,
            title = draft.title,
            username = draft.username,
            urls = listOf(draft.url).filter { it.isNotBlank() },
            groupId = null,
            groupName = null,
            hasPassword = true,
            hasTotp = false,
            totpPeriod = null,
            attachments = 0u,
            modified = 0u,
            trashed = null,
            used = null,
            tags = emptyList(),
            passkey = null,
        )
    }

    @Synchronized
    fun clear() {
        sealed.clear()
    }

    private fun read(): Pair<List<LockedLogin>, Map<String, String>> {
        val text = sealed.read() ?: return emptyList<LockedLogin>() to emptyMap()
        return runCatching {
            val json = JSONObject(text)
            val saves = json.optJSONArray("saves") ?: JSONArray()
            val items = (0 until saves.length()).map { index ->
                val item = saves.getJSONObject(index)
                LockedLogin(
                    record = item.getString("record"),
                    title = item.getString("title"),
                    username = item.optString("username").takeIf { !item.isNull("username") && it.isNotEmpty() },
                    password = item.getString("password"),
                    domain = item.optString("domain").takeIf { !item.isNull("domain") && it.isNotEmpty() },
                    packageName = item.optString("package").takeIf { !item.isNull("package") && it.isNotEmpty() },
                    url = item.optString("url"),
                    created = item.getLong("created"),
                    viaApp = item.optBoolean("via_app"),
                    held = item.optBoolean("held"),
                )
            }
            val resolvedJson = json.optJSONObject("resolved") ?: JSONObject()
            val resolved = resolvedJson.keys().asSequence().associateWith { key -> resolvedJson.getString(key) }
            items to resolved
        }.getOrDefault(emptyList<LockedLogin>() to emptyMap())
    }

    private fun write(saves: List<LockedLogin>, resolved: Map<String, String>) {
        val json = JSONObject()
        val array = JSONArray()
        saves.forEach { draft ->
            array.put(
                JSONObject()
                    .put("record", draft.record)
                    .put("title", draft.title)
                    .put("username", draft.username ?: JSONObject.NULL)
                    .put("password", draft.password)
                    .put("domain", draft.domain ?: JSONObject.NULL)
                    .put("package", draft.packageName ?: JSONObject.NULL)
                    .put("url", draft.url)
                    .put("created", draft.created)
                    .put("via_app", draft.viaApp)
                    .put("held", draft.held),
            )
        }
        json.put("saves", array)
        val known = JSONObject()
        resolved.entries.toList().takeLast(MAX_RESOLVED).forEach { (record, item) -> known.put(record, item) }
        json.put("resolved", known)
        sealed.write(json.toString())
    }

    private companion object {
        const val MAX_ITEMS = 50
        const val MAX_RESOLVED = 100
    }
}
