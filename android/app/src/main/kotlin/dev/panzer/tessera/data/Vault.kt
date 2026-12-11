package dev.panzer.tessera.data

import android.content.Context
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.Entry
import uniffi.tessera.FieldValue
import uniffi.tessera.GroupInfo
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.Style
import uniffi.tessera.SyncResult
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException
import uniffi.tessera.Version

enum class Stage { Unpaired, Locked, Unlocked }

data class SyncState(val running: Boolean = false, val last: Long = 0, val error: String? = null)

class Vault(context: Context, private val settings: Settings, private val index: AutofillIndex) {
    private val core = Tessera(File(context.filesDir, "vault").path)
    private val io = Dispatchers.IO.limitedParallelism(1)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var pendingSync: Job? = null

    private val _stage = MutableStateFlow(if (core.isSetUp()) Stage.Locked else Stage.Unpaired)
    val stage: StateFlow<Stage> = _stage.asStateFlow()

    private val _entries = MutableStateFlow<List<Entry>>(emptyList())
    val entries: StateFlow<List<Entry>> = _entries.asStateFlow()

    private val _groups = MutableStateFlow<List<GroupInfo>>(emptyList())
    val groups: StateFlow<List<GroupInfo>> = _groups.asStateFlow()

    private val _sync = MutableStateFlow(SyncState())
    val sync: StateFlow<SyncState> = _sync.asStateFlow()

    init {
        scope.launch { _sync.value = _sync.value.copy(last = settings.values.first().lastSync) }
    }

    private suspend fun <T> call(block: (Tessera) -> T): T = run(io, block)

    private suspend fun <T> network(block: (Tessera) -> T): T = run(Dispatchers.IO, block)

    private suspend fun <T> run(dispatcher: kotlinx.coroutines.CoroutineDispatcher, block: (Tessera) -> T): T = withContext(dispatcher) {
        try {
            block(core)
        } catch (error: TesseraException.Locked) {
            forget()
            throw error
        } catch (error: TesseraException.Rekeyed) {
            forget()
            throw error
        }
    }

    private fun forget() {
        _entries.value = emptyList()
        _groups.value = emptyList()
        if (_stage.value == Stage.Unlocked) _stage.value = Stage.Locked
    }

    suspend fun pair(link: String, name: String) {
        val (host, port) = Hub.inviteHost(link) ?: throw TesseraException.Invalid("This is not a Tessera pairing link")
        val address = Hub.resolve(host, port)
        network { it.pair(link.trim(), name, address) }
        _stage.value = Stage.Locked
    }

    suspend fun unlock(password: String) {
        call { it.unlock(password) }
        opened()
    }

    suspend fun unlockWith(secret: ByteArray) {
        try {
            call { it.unlockWithSecret(secret) }
        } finally {
            secret.fill(0)
        }
        opened()
    }

    private suspend fun opened() {
        call { it.purgeExpired() }
        reload()
    }

    fun enter() {
        if (!core.isUnlocked()) return
        _stage.value = Stage.Unlocked
        syncSoon(0)
    }

    suspend fun keySecret(): ByteArray = call { it.keySecret() }

    fun lock() {
        pendingSync?.cancel()
        core.lock()
        forget()
    }

    suspend fun reload() {
        val (entries, groups) = call { it.entries() to it.groups() }
        _entries.value = entries
        _groups.value = groups
        withContext(Dispatchers.IO) { runCatching { index.save(entries) } }
    }

    suspend fun item(id: String): ItemDetails = call { it.item(id) }

    suspend fun totp(id: String): Code = call { it.totp(id) }

    suspend fun history(id: String): List<Version> = call { it.history(id) }

    suspend fun trashed(): List<Entry> = call { it.trashed() }

    suspend fun generate(style: Style, length: Int): String = call { it.generate(style, length.toUInt()) }

    suspend fun attachment(id: String, attachment: AttachmentInfo): ByteArray = call { it.attachment(id, attachment.id) }

    suspend fun create(kind: Kind, fields: List<FieldValue>, group: String?): String = changed { it.create(kind, fields, group) }

    suspend fun update(id: String, fields: List<FieldValue>, group: String?) = changed {
        it.update(id, fields)
        it.moveTo(id, group)
    }

    suspend fun moveTo(id: String, group: String?) = changed { it.moveTo(id, group) }

    suspend fun trash(id: String) = changed { it.trash(id) }

    suspend fun restore(id: String) = changed { it.restore(id) }

    suspend fun purge(id: String) = changed { it.purge(id) }

    suspend fun revert(id: String, version: Version) = changed { it.revert(id, version) }

    suspend fun createGroup(name: String): String = changed { it.createGroup(name) }

    suspend fun renameGroup(id: String, name: String) = changed { it.renameGroup(id, name) }

    suspend fun deleteGroup(id: String) = changed { it.deleteGroup(id) }

    suspend fun attach(id: String, name: String, data: ByteArray): String = changed { it.attach(id, name, data) }

    suspend fun detach(id: String, attachment: String) = changed { it.detach(id, attachment) }

    private suspend fun <T> changed(block: (Tessera) -> T): T {
        val result = call(block)
        reload()
        syncSoon(SYNC_DELAY_MILLIS)
        return result
    }

    fun syncSoon(delayMillis: Long) {
        if (_stage.value != Stage.Unlocked) return
        pendingSync?.cancel()
        pendingSync = scope.launch {
            delay(delayMillis)
            runCatching { syncNow() }
        }
    }

    suspend fun syncNow(): SyncResult {
        _sync.value = _sync.value.copy(running = true)
        return try {
            val address = address()
            val result = network { it.sync(address) }
            val now = System.currentTimeMillis()
            settings.setLastSync(now)
            _sync.value = SyncState(running = false, last = now, error = null)
            reload()
            result
        } catch (error: Throwable) {
            _sync.value = _sync.value.copy(running = false, error = describe(error))
            throw error
        }
    }

    suspend fun changePassword(current: String, new: String) {
        val address = address()
        network { it.changePassword(address, current, new) }
        reload()
    }

    suspend fun fetch(): Int {
        val address = address()
        val fetched = network { it.fetch(address) }.toInt()
        if (fetched > 0 && core.isUnlocked()) reload()
        return fetched
    }

    suspend fun registerPush(token: String) {
        val address = address()
        network { it.registerPush(address, token) }
    }

    suspend fun relayCode(code: SmsCode) {
        val address = address()
        network { it.relayCode(address, code.code, code.sender) }
    }

    fun isPaired(): Boolean = _stage.value != Stage.Unpaired

    private suspend fun address(): String {
        val hub = call { it.hub() } ?: throw TesseraException.Invalid("This phone is not paired")
        return Hub.resolve(hub.host, hub.port.toInt())
    }

    private companion object {
        const val SYNC_DELAY_MILLIS = 1_500L
    }
}
