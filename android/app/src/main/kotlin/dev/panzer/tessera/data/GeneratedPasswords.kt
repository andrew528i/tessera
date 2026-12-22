package dev.panzer.tessera.data

import android.content.Context
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

data class GeneratedPassword(
    val id: String,
    val password: String,
    val domain: String?,
    val packageName: String?,
    val created: Long,
    val username: String? = null,
    val place: String? = null,
)

class GeneratedPasswords(context: Context) {
    private val sealed = SealedFile(context, "generated-passwords.bin", "tessera.generated-passwords")
    private val _items = MutableStateFlow<List<GeneratedPassword>>(emptyList())
    val items: StateFlow<List<GeneratedPassword>> = _items.asStateFlow()
    @Volatile private var memoryAllowed = false
    @Volatile private var unsaved: List<GeneratedPassword>? = null

    @Synchronized
    fun keepUnsaved() {
        if (unsaved == null) unsaved = emptyList()
    }

    @Synchronized
    fun keepSaved() {
        unsaved = null
    }

    @Synchronized
    fun allowMemory() {
        memoryAllowed = true
    }

    @Synchronized
    fun load(now: Long = System.currentTimeMillis()): List<GeneratedPassword> {
        val stored = unsaved ?: runCatching {
            val json = JSONArray(sealed.read() ?: "[]")
            (0 until json.length()).map { index ->
                val item = json.getJSONObject(index)
                GeneratedPassword(
                    id = item.getString("id"),
                    password = item.getString("password"),
                    domain = item.optString("domain").takeIf { !item.isNull("domain") },
                    packageName = item.optString("package").takeIf { !item.isNull("package") },
                    created = item.getLong("created"),
                    username = item.optString("username").takeIf { !item.isNull("username") && it.isNotEmpty() },
                    place = item.optString("place").takeIf { item.has("place") && !item.isNull("place") && it.isNotEmpty() },
                )
            }
        }.getOrDefault(emptyList())
        val kept = stored.filter { now - it.created < KEEP_MILLIS }.take(MAX_ITEMS)
        if (memoryAllowed) _items.value = kept
        return kept
    }

    @Synchronized
    fun recent(domain: String?, packageName: String?, now: Long = System.currentTimeMillis()): GeneratedPassword? =
        load(now).firstOrNull { it.domain == domain && it.packageName == packageName && now - it.created < SIGNUP_MILLIS }

    @Synchronized
    fun find(id: String): GeneratedPassword? = load().firstOrNull { it.id == id }

    @Synchronized
    fun fromThisPhoneOnly(): List<GeneratedPassword> = load().filter { '-' in it.id }

    @Synchronized
    fun keep(password: String, domain: String?, packageName: String?, username: String?, now: Long = System.currentTimeMillis()): String {
        val id = UUID.randomUUID().toString()
        replace(listOf(GeneratedPassword(id, password, domain, packageName, now, username)) + load(now).filter { it.password != password })
        return id
    }

    @Synchronized
    fun replace(items: List<GeneratedPassword>) {
        val kept = items.take(MAX_ITEMS)
        if (unsaved != null) {
            unsaved = kept
            if (memoryAllowed) _items.value = kept
            return
        }
        val json = JSONArray()
        kept.forEach { item ->
            json.put(
                JSONObject()
                    .put("id", item.id)
                    .put("password", item.password)
                    .put("domain", item.domain ?: JSONObject.NULL)
                    .put("package", item.packageName ?: JSONObject.NULL)
                    .put("created", item.created)
                    .put("username", item.username ?: JSONObject.NULL)
                    .put("place", item.place ?: JSONObject.NULL),
            )
        }
        sealed.write(json.toString())
        if (memoryAllowed) _items.value = kept
    }

    @Synchronized
    fun forgetPassword(password: String): Boolean {
        val current = load()
        val kept = current.filter { it.password != password }
        if (kept.size == current.size) return false
        replace(kept)
        return true
    }

    @Synchronized
    fun forgetMemory() {
        memoryAllowed = false
        _items.value = emptyList()
        if (unsaved != null) unsaved = emptyList()
    }

    @Synchronized
    fun clear() {
        sealed.clear()
        unsaved = null
        memoryAllowed = false
        _items.value = emptyList()
    }

    companion object {
        const val SIGNUP_MILLIS = 2L * 60 * 60 * 1000
        private const val MAX_ITEMS = 100
        private const val KEEP_MILLIS = 180L * 24 * 60 * 60 * 1000
    }
}
