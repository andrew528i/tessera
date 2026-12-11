package dev.panzer.tessera.data

import android.content.Context
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

data class GeneratedPassword(val id: String, val password: String, val domain: String?, val packageName: String?, val created: Long)

class GeneratedPasswords(context: Context) {
    private val sealed = SealedFile(context, "generated-passwords.bin", "tessera.generated-passwords")
    private val _items = MutableStateFlow<List<GeneratedPassword>>(emptyList())
    val items: StateFlow<List<GeneratedPassword>> = _items.asStateFlow()

    @Synchronized
    fun load(now: Long = System.currentTimeMillis()): List<GeneratedPassword> {
        val stored = runCatching {
            val json = JSONArray(sealed.read() ?: "[]")
            (0 until json.length()).map { index ->
                val item = json.getJSONObject(index)
                GeneratedPassword(
                    id = item.getString("id"),
                    password = item.getString("password"),
                    domain = item.optString("domain").takeIf { !item.isNull("domain") },
                    packageName = item.optString("package").takeIf { !item.isNull("package") },
                    created = item.getLong("created"),
                )
            }
        }.getOrDefault(emptyList())
        val kept = stored.filter { now - it.created < KEEP_MILLIS }.take(MAX_ITEMS)
        _items.value = kept
        return kept
    }

    @Synchronized
    fun add(password: String, domain: String?, packageName: String?, now: Long = System.currentTimeMillis()): GeneratedPassword {
        val item = GeneratedPassword(UUID.randomUUID().toString(), password, domain, packageName, now)
        store(listOf(item) + load(now).filter { it.password != password })
        return item
    }

    @Synchronized
    fun remove(id: String) = store(load().filter { it.id != id })

    @Synchronized
    fun restore(item: GeneratedPassword) = store((load().filter { it.id != item.id } + item).sortedByDescending { it.created })

    @Synchronized
    fun saved(password: String) {
        val items = load()
        if (items.any { it.password == password }) store(items.filter { it.password != password })
    }

    private fun store(items: List<GeneratedPassword>) {
        val kept = items.take(MAX_ITEMS)
        val json = JSONArray()
        kept.forEach { item ->
            json.put(
                JSONObject()
                    .put("id", item.id)
                    .put("password", item.password)
                    .put("domain", item.domain ?: JSONObject.NULL)
                    .put("package", item.packageName ?: JSONObject.NULL)
                    .put("created", item.created),
            )
        }
        sealed.write(json.toString())
        _items.value = kept
    }

    private companion object {
        const val MAX_ITEMS = 100
        const val KEEP_MILLIS = 180L * 24 * 60 * 60 * 1000
    }
}
