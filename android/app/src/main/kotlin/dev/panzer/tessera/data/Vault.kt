package dev.panzer.tessera.data

import android.content.Context
import java.io.File
import kotlinx.coroutines.CancellationException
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.Entry
import uniffi.tessera.FieldValue
import uniffi.tessera.GroupInfo
import uniffi.tessera.ItemDetails
import uniffi.tessera.InviteInfo
import uniffi.tessera.Kind
import uniffi.tessera.PeerInfo
import uniffi.tessera.Style
import uniffi.tessera.SyncResult
import uniffi.tessera.Target
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException
import uniffi.tessera.Version

enum class Stage { Unpaired, Locked, Unlocked }

data class SyncState(val running: Boolean = false, val last: Long = 0, val error: String? = null, val offline: Boolean = false)

class Vault(context: Context, private val settings: Settings, private val index: AutofillIndex) {
    private val core = Tessera(File(context.filesDir, "vault").path)
    private val io = Dispatchers.IO.limitedParallelism(1)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var pendingSync: Job? = null
    private val serving = Mutex()

    private val _stage = MutableStateFlow(if (core.isSetUp()) Stage.Locked else Stage.Unpaired)
    val stage: StateFlow<Stage> = _stage.asStateFlow()

    private val _gated = MutableStateFlow(false)
    val gated: StateFlow<Boolean> = _gated.asStateFlow()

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
        val inviter = runCatching { core.inviteHost(link.trim()) }.getOrElse { throw TesseraException.Invalid("This is not a Tessera pairing link") }
        val address = Addresses.resolve(inviter.address) ?: throw TesseraException.Network("${inviter.name} is not on this network")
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
        _gated.value = false
        _stage.value = Stage.Unlocked
        syncSoon(0)
    }

    fun gate() {
        if (_stage.value == Stage.Unlocked) _gated.value = true
    }

    fun ungate() {
        _gated.value = false
    }

    suspend fun checkTotp(text: String) = call { it.checkTotp(text) }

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
            val result = exchange()
            Diagnostics.log("sync", "with ${result.peers} devices: ${result.received} received, ${result.sent} sent, ${result.files} files, failures=${result.failures}")
            val now = System.currentTimeMillis()
            settings.setLastSync(now)
            _sync.value = SyncState(running = false, last = now, error = null)
            reload()
            result
        } catch (cancelled: CancellationException) {
            _sync.value = _sync.value.copy(running = false)
            throw cancelled
        } catch (error: Throwable) {
            Diagnostics.log("sync", "failed: ${describe(error)}")
            _sync.value = _sync.value.copy(running = false, error = describe(error), offline = error is NoPeers || error is TesseraException.Network)
            throw error
        }
    }

    suspend fun fetch(): Int {
        val result = exchange()
        if (result.received > 0u && core.isUnlocked()) reload()
        return result.received.toInt()
    }

    private suspend fun exchange(): SyncResult {
        val others = call { it.peers() }.filter { !it.`this` }
        val desktops = resolve(others.filter { it.desktop })
        val first = if (desktops.isEmpty()) null else network { it.sync(desktops) }
        val result = if (first != null && first.peers > 0u) first else {
            val phones = resolve(others.filter { !it.desktop })
            val second = if (phones.isEmpty()) null else network { it.sync(phones) }
            second?.copy(failures = first?.failures.orEmpty() + second.failures) ?: first ?: throw NoPeers()
        }
        if (result.peers == 0u) {
            Diagnostics.log("sync", "nobody reachable: ${result.failures}")
            throw NoPeers()
        }
        return result
    }

    private suspend fun resolve(peers: List<PeerInfo>): List<Target> =
        peers.flatMap { peer -> peer.addresses.mapNotNull { address -> Addresses.resolve(address)?.let { Target(peer.fingerprint, peer.name, it) } } }

    suspend fun changePassword(current: String, new: String) {
        network { it.changePassword(current, new) }
        reload()
        syncSoon(0)
    }

    suspend fun registerPush(token: String) {
        call { it.setPushToken(token) }
    }

    suspend fun relayCode(code: SmsCode) {
        val targets = resolve(call { it.peers() }.filter { !it.`this` && it.desktop })
        if (targets.isEmpty() || network { it.relayCode(targets, code.code, code.sender) } == 0u) throw NoPeers()
    }

    suspend fun devices(): List<PeerInfo> = call { it.peers() }

    suspend fun renameDevice(fingerprint: String, name: String) {
        call { it.renameDevice(fingerprint, name) }
        syncSoon(0)
    }

    suspend fun removeDevice(fingerprint: String) {
        call { it.removeDevice(fingerprint) }
        syncSoon(0)
    }

    suspend fun invite(host: String, name: String?): InviteInfo {
        serve(host)
        return call { it.invite(name) }
    }

    suspend fun serve(host: String) {
        serving.withLock { network { it.serve(host) } }
    }

    suspend fun stopServing() {
        serving.withLock { network { it.stopServing() } }
    }

    suspend fun needsRecovery(): Boolean = call { it.needsRecovery() }

    suspend fun recover(password: String): Int {
        val recovered = call { it.recover(password) }.toInt()
        reload()
        syncSoon(0)
        return recovered
    }

    fun isPaired(): Boolean = _stage.value != Stage.Unpaired

    private companion object {
        const val SYNC_DELAY_MILLIS = 1_500L
    }
}
