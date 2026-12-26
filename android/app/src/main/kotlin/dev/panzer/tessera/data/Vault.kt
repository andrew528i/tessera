package dev.panzer.tessera.data

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import dev.panzer.tessera.Features
import dev.panzer.tessera.R
import dev.panzer.tessera.autofill.BrowserDomains
import dev.panzer.tessera.autofill.ConfirmedSaves
import dev.panzer.tessera.autofill.PendingGenerated
import dev.panzer.tessera.autofill.RecentCards
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target as FillTarget
import dev.panzer.tessera.autofill.TesseraAutofillService
import dev.panzer.tessera.ui.CARD_NUMBER
import dev.panzer.tessera.ui.USERNAME
import java.io.File
import java.util.UUID
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.tessera.AttachmentInfo
import uniffi.tessera.Code
import uniffi.tessera.CreatedPasskey
import uniffi.tessera.Entry
import uniffi.tessera.FieldValue
import uniffi.tessera.HiddenInfo
import uniffi.tessera.ActivityInfo
import uniffi.tessera.ExportedFile
import uniffi.tessera.FileImportResult
import uniffi.tessera.GroupInfo
import uniffi.tessera.ImportFormat
import uniffi.tessera.ImportSourceInfo
import uniffi.tessera.ConflictChoice
import uniffi.tessera.ImportChoices
import uniffi.tessera.ImportPreview
import uniffi.tessera.ImportResult
import uniffi.tessera.ImportRowDetails
import uniffi.tessera.InboxResult
import uniffi.tessera.MoveInput
import uniffi.tessera.PasskeyCaller
import uniffi.tessera.Placement
import uniffi.tessera.SaveMatch
import uniffi.tessera.SaveResult
import uniffi.tessera.SavedLogin
import uniffi.tessera.UndoPreview
import uniffi.tessera.ItemDetails
import uniffi.tessera.CodeOwner
import uniffi.tessera.GuestInfo
import uniffi.tessera.InviteInfo
import uniffi.tessera.JoinInfo
import uniffi.tessera.Kind
import uniffi.tessera.NetworkObstacle
import uniffi.tessera.PasswordHealth
import uniffi.tessera.PeerInfo
import uniffi.tessera.Style
import uniffi.tessera.SyncResult
import uniffi.tessera.Tag
import uniffi.tessera.TagLabel
import uniffi.tessera.Target
import uniffi.tessera.Tessera
import uniffi.tessera.TesseraException
import uniffi.tessera.Version
import uniffi.tessera.WebsiteIconInfo
import uniffi.tessera.LockAfter
import uniffi.tessera.LockEvents
import uniffi.tessera.TotpDestination
import uniffi.tessera.VerifiedHosts
import uniffi.tessera.fillSameTarget
import uniffi.tessera.fillSessionDeadline
import uniffi.tessera.fillSessionEnds
import uniffi.tessera.lockDeadline
import uniffi.tessera.lockDue
import uniffi.tessera.maskedValue

enum class Stage { Unpaired, Locked, Unlocked }

const val ORDINARY_SPACE = ""

sealed interface DeletionTarget {
    data class Move(val group: String?) : DeletionTarget
    data object Trash : DeletionTarget
}

private operator fun SyncResult.plus(other: SyncResult) = SyncResult(
    received = received + other.received,
    sent = sent + other.sent,
    files = files + other.files,
    peers = peers + other.peers,
    reached = reached + other.reached,
    failures = failures + other.failures,
    offline = (offline + other.offline).distinct(),
    waiting = (waiting + other.waiting).distinct(),
    inbox = inbox + other.inbox,
)

internal fun visible(entries: List<Entry>): List<Entry> =
    entries.filter(::visible).map { entry -> entry.copy(tags = entry.tags.filter(::visible)) }

internal fun visible(groups: List<GroupInfo>, entries: List<Entry>): List<GroupInfo> =
    groups.map { group -> group.copy(count = group.count - entries.count { it.groupId == group.id && !visible(it) }.toUInt()) }

private fun visible(entry: Entry): Boolean = Features.SSH_KEYS || entry.kind != Kind.SSH

private fun visible(tag: Tag): Boolean = when (tag) {
    Tag.SSH -> Features.SSH_KEYS
    Tag.FILES -> Features.FILES
    else -> true
}

data class SyncState(val running: Boolean = false, val last: Long = 0, val error: String? = null, val offline: List<String> = emptyList(), val waiting: List<String> = emptyList())

data class ItemOpening(val item: ItemDetails, val code: Result<Code>?)

class Vault(
    private val context: Context,
    private val settings: Settings,
    private val index: AutofillIndex,
    private val history: GeneratedPasswords,
    private val locked: LockedSaves,
    private val link: () -> Link = { linkOf(context) },
) {
    private val directory = File(context.filesDir, "vault").path
    private val logs = File(context.getExternalFilesDir(null) ?: context.filesDir, "logs").path
    private var core = openCore()
    private fun openCore(): Tessera = Tessera(directory).also { it.setJournal(logs) }
    val nearby = Nearby(context)
    private val io = Dispatchers.IO.limitedParallelism(1)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var pendingSync: Job? = null
    private var retrying: Job? = null
    private var arrival: Job? = null
    private var backfill: Job? = null
    private val serving = Mutex()
    private val syncing = Mutex()
    @Volatile var space: String = ORDINARY_SPACE
        private set
    internal var spaceOpened: (String) -> Unit = {}
    internal var vaultLeft: () -> Unit = {}
    @Volatile internal var beforeSync: (suspend () -> Unit)? = null
    @Volatile private var hiddenOpen = false
        set(value) {
            field = value
            Diagnostics.hiddenOpen = value
        }
    @Volatile private var lastSpaceHidden = false
    @Volatile private var lastSpaceKnown = false
    private val openings = java.util.concurrent.ConcurrentHashMap<String, ItemOpening>()
    internal val searchOrders = java.util.concurrent.ConcurrentHashMap<String, List<String>>()

    private val _joinedThrough = MutableStateFlow(core.joinedThrough())
    val joinedThrough: StateFlow<String?> = _joinedThrough.asStateFlow()
    private val _stage = MutableStateFlow(if (core.isSetUp()) Stage.Locked else Stage.Unpaired)
    val stage: StateFlow<Stage> = _stage.asStateFlow()

    private val _session = MutableStateFlow<FillTarget?>(null)
    val session: StateFlow<FillTarget?> = _session.asStateFlow()

    private val _unlock = MutableStateFlow(Random.nextLong())
    val unlock: StateFlow<Long> = _unlock.asStateFlow()

    internal var clock: () -> Long = SystemClock::elapsedRealtime
    @Volatile internal var searchHook: (() -> Unit)? = null
    private val sessionLock = VaultLock { clock() }
    internal var lockAfter: LockAfter
        get() = sessionLock.lockAfter
        set(value) {
            sessionLock.lockAfter = value
        }
    private val handler = Handler(Looper.getMainLooper())
    private val lockTimer = Runnable { checkLock() }

    private val _entries = MutableStateFlow<List<Entry>>(emptyList())
    val entries: StateFlow<List<Entry>> = _entries.asStateFlow()

    private val _loaded = MutableStateFlow(false)
    val loaded: StateFlow<Boolean> = _loaded.asStateFlow()

    private val _groups = MutableStateFlow<List<GroupInfo>>(emptyList())
    val groups: StateFlow<List<GroupInfo>> = _groups.asStateFlow()

    private val _sync = MutableStateFlow(SyncState())
    val sync: StateFlow<SyncState> = _sync.asStateFlow()

    private val _lockedNotice = MutableStateFlow<List<InboxResult>?>(null)
    val lockedNotice: StateFlow<List<InboxResult>?> = _lockedNotice.asStateFlow()

    private val _held = MutableStateFlow<List<LockedLogin>>(emptyList())
    val held: StateFlow<List<LockedLogin>> = _held.asStateFlow()

    private val _newerFormat = MutableStateFlow(false)
    val newerFormat: StateFlow<Boolean> = _newerFormat.asStateFlow()

    private val _hiddenInfo = MutableStateFlow<HiddenInfo?>(null)
    val hiddenInfo: StateFlow<HiddenInfo?> = _hiddenInfo.asStateFlow()

    init {
        scope.launch { _sync.value = _sync.value.copy(last = settings.values.first().lastSync) }
    }

    private suspend fun <T> call(block: (Tessera) -> T): T = run(io, block)

    private suspend fun <T> stateless(block: (Tessera) -> T): T = run(Dispatchers.Default, block)

    private suspend fun <T> network(block: (Tessera) -> T): T = run(Dispatchers.IO, block)

    private suspend fun <T> run(dispatcher: kotlinx.coroutines.CoroutineDispatcher, block: (Tessera) -> T): T = withContext(dispatcher) {
        try {
            block(core)
        } catch (error: TesseraException.Locked) {
            forget()
            throw error
        } catch (error: TesseraException.Rekeyed) {
            val hidden = hiddenOpen || lastSpaceHidden
            forget()
            if (hidden) throw SessionClosed()
            throw error
        }
    }

    private fun forget() {
        history.forgetMemory()
        openings.clear()
        searchOrders.clear()
        if (hiddenOpen) {
            RecentLogins.clear()
            RecentCards.clear()
            ConfirmedSaves.clear()
            PendingGenerated.clearAll()
            BrowserDomains.clear()
            _lockedNotice.value = null
            File(context.cacheDir, Diagnostics.SHARED).deleteRecursively()
        }
        _entries.value = emptyList()
        _groups.value = emptyList()
        _loaded.value = false
        _newerFormat.value = false
        _hiddenInfo.value = null
        _held.value = emptyList()
        hiddenOpen = false
        handler.removeCallbacks(lockTimer)
        _session.value = null
        sessionLock.forget()
        if (_stage.value == Stage.Unlocked) _stage.value = Stage.Locked
    }

    suspend fun pair(link: String, name: String) {
        val inviter = runCatching { core.inviteHost(link.trim()) }.getOrElse { throw TesseraException.Invalid("This is not a Tessera pairing link") }
        val address = Addresses.resolve(inviter.address) ?: throw TesseraException.Network("${inviter.name} is not on this network")
        network { it.pair(link.trim(), name, address) }
        sessionLock.forget()
        _stage.value = Stage.Locked
    }

    private var joinEnd: Job? = null

    suspend fun joinStart(name: String) {
        joinEnd?.let { if (it.isActive) it.cancelAndJoin() }
        network { core ->
            if (joinEnd != null) core.joinStop()
            core.joinStart(name)
        }
        joinEnd = null
    }

    suspend fun joinStatus(found: Map<String, String>): JoinInfo = network { core ->
        core.joinFound(core.joinTags().mapNotNull(found::get))
        core.joinStatus()
    }

    suspend fun joinRenew() = network { it.joinRenew() }

    fun joinStop(afterMillis: Long = 0) {
        LocalNetwork.release(context)
        joinEnd = scope.launch {
            delay(afterMillis)
            network { it.joinStop() }
        }
    }

    fun joined() {
        sessionLock.forget()
        _joinedThrough.value = core.joinedThrough()
        _stage.value = Stage.Locked
        joinStop(JOIN_FAREWELL_MILLIS)
    }

    suspend fun joinLeave() {
        network { it.joinLeave() }
        _joinedThrough.value = null
        _stage.value = Stage.Unpaired
    }

    suspend fun codeOwner(link: String): CodeOwner = stateless { it.codeOwner(link) }

    private var guestTag: String? = null
    private var guestHost: String? = null

    suspend fun expectGuest(link: String) {
        guestTag = call { it.guestExpect(link) }
        guestHost = null
        followNetwork()
    }

    suspend fun followNetwork() {
        val place = LocalNetwork.place(context)
        LocalNetwork.hold(context, place)
        val tag = guestTag ?: return
        val reached = place?.address?.takeIf { LocalNetwork.state(context).allowed }
        if (reached == guestHost) return
        guestHost = reached
        if (place != null) {
            serve(place.address)
            Addresses.split(network { it.serve(place.address) })?.let { (_, port) -> nearby.host(tag, port) }
        }
    }

    suspend fun networkMissing(): NetworkObstacle? = stateless { it.networkMissing(LocalNetwork.state(context)) }

    suspend fun guestObstacle(): NetworkObstacle? = stateless { it.guestObstacle(LocalNetwork.state(context)) }

    suspend fun answerGuest(allow: Boolean) {
        val known = devices().map { it.fingerprint }.toSet()
        call { it.guestAnswer(allow) }
        if (allow) shareNewcomer(known, GUEST_MILLIS)
    }

    suspend fun guest(): GuestInfo? = network { it.guestStatus() }

    fun stopGuest(refused: Boolean) {
        guestTag = null
        LocalNetwork.release(context)
        nearby.unhost()
        val _ = scope.launch {
            network {
                if (refused) it.guestAnswer(false)
                it.guestStop()
            }
        }
    }

    suspend fun createVault(password: String, name: String, hidden: String? = null) {
        if (hidden.isNullOrEmpty()) call { it.createVault(password, name) } else call { it.createVaultWithHidden(password, hidden, name) }
        opened()
    }

    suspend fun backupCreated(backup: ByteArray): Long = stateless { it.backupCreated(backup).toLong() }

    suspend fun restoreVault(backup: ByteArray, password: String, name: String): ImportResult {
        val restored = call { it.restoreVault(backup, password, name) }
        opened()
        return restored
    }

    suspend fun exportBackup(password: String): ByteArray = call { it.exportBackup(password) }

    suspend fun exportPasskey(id: String, credentialId: String?, password: String): String = call { it.exportPasskey(id, credentialId, password) }

    suspend fun importBackup(backup: ByteArray, password: String): ImportResult = changed { it.importBackup(backup, password) }

    suspend fun detectFormat(fileName: String, data: ByteArray): ImportFormat? = stateless { it.detectFormat(fileName, data) }

    fun importSource(format: ImportFormat): String = core.importSource(format)

    fun importSources(detectedBrowsers: List<String>): List<ImportSourceInfo> = core.importSources(detectedBrowsers)

    fun needsPassword(format: ImportFormat): Boolean = core.needsPassword(format)

    suspend fun previewImport(format: ImportFormat, data: ByteArray, password: String?, keyFile: ByteArray?): ImportPreview =
        call { it.previewImport(format, data, password, keyFile) }

    suspend fun previewRowDetails(format: ImportFormat, data: ByteArray, password: String?, keyFile: ByteArray?, key: String): ImportRowDetails =
        call { it.previewRowDetails(format, data, password, keyFile, key) }

    suspend fun importFile(
        format: ImportFormat,
        data: ByteArray,
        password: String?,
        keyFile: ByteArray?,
        placement: Placement,
        group: String?,
        choices: ImportChoices = ImportChoices(null, emptyMap(), ConflictChoice.KEEP_BOTH),
    ): FileImportResult = changed { it.importFile(format, data, password, keyFile, placement, group, choices) }

    suspend fun undoPreview(activity: String): UndoPreview = call { it.undoPreviewImport(activity) }

    suspend fun undoImport(activity: String): UInt = changed { it.undoImport(activity) }

    suspend fun activity(): List<ActivityInfo> = call { it.activity() }

    suspend fun exportFile(password: String): ExportedFile = changed { it.exportFile(password) }

    suspend fun reset(password: String) {
        call { it.leave(password) }
        finishReset()
    }

    suspend fun resetUnlocked() {
        call { it.leaveUnlocked() }
        finishReset()
    }

    suspend fun resetWithSecret(secret: ByteArray) {
        try {
            call { it.leaveWithSecret(secret) }
        } finally {
            secret.fill(0)
        }
        finishReset()
    }

    private suspend fun finishReset() {
        if (call { it.peers() }.any { !it.`this` }) {
            withTimeoutOrNull(RESET_SYNC_MILLIS) { runCatching { exchange() } }
        }
        pendingSync?.cancel()
        backfill?.cancel()
        backfill = null
        val _ = runCatching { stopServing() }
        withContext(io) {
            core.wipe()
            core = openCore()
        }
        withContext(Dispatchers.IO) {
            index.clear()
            history.clear()
            locked.clear()
        }
        settings.forgetVault()
        vaultLeft()
        Diagnostics.log("vault", "this phone left its vault and was reset")
        lastSpaceHidden = false
        forget()
        _sync.value = SyncState()
        _stage.value = Stage.Unpaired
        _lockedNotice.value = null
        _newerFormat.value = false
    }

    suspend fun unlock(password: String) {
        call { it.unlock(password) }
        opened()
    }

    suspend fun needsPasswordOnce(): Boolean = call { it.needsPasswordOnce() }

    suspend fun confirmPassword(password: String) = call { it.confirmPassword(password) }

    suspend fun unlockWith(secret: ByteArray) {
        try {
            call { it.unlockWithSecret(secret) }
        } finally {
            secret.fill(0)
        }
        opened()
    }

    private suspend fun opened() {
        _joinedThrough.value = null
        val spaceBefore = space.takeIf { lastSpaceKnown }
        hiddenOpen = runCatching { call { it.isHidden() } }.getOrDefault(false)
        lastSpaceHidden = hiddenOpen
        lastSpaceKnown = true
        space = call { it.hiddenSpace() } ?: ORDINARY_SPACE
        val moved = spaceBefore != null && spaceBefore != space
        if (moved) leaveSpace(spaceBefore != ORDINARY_SPACE)
        spaceOpened(space)
        if (hiddenOpen) history.keepUnsaved() else history.keepSaved()
        history.allowMemory()
        call { it.purgeExpired() }
        applyPending(notify = true)
        nameNetworks()
        reload()
        _hiddenInfo.value = runCatching { call { it.hiddenStatus() } }.getOrNull()
        _held.value = withContext(Dispatchers.IO) { locked.load().filter { it.held } }
        if (!hiddenOpen) forgetForeignGroup()
        if (moved && _stage.value == Stage.Unlocked) _unlock.value = Random.nextLong()
    }

    private fun leaveSpace(hidden: Boolean) {
        openings.clear()
        searchOrders.clear()
        if (!hidden) return
        RecentLogins.clear()
        RecentCards.clear()
        ConfirmedSaves.clear()
        PendingGenerated.clearAll()
        BrowserDomains.clear()
        _lockedNotice.value = null
    }

    private suspend fun forgetForeignGroup() {
        val kept = settings.values.first().saveGroup
        if (kept.isNotEmpty() && _groups.value.none { it.id == kept }) settings.setSaveGroup(null)
    }

    fun isHidden(): Boolean = hiddenOpen

    fun isHiddenLastSpace(): Boolean = lastSpaceHidden

    fun clearLockedNotice() {
        _lockedNotice.value = null
    }

    suspend fun canSaveLocked(): Boolean = call { it.canSaveLocked() }

    fun lockedUse() {
        if (_stage.value != Stage.Unlocked) scope.launch(Dispatchers.IO) { runCatching { core.lockedUse() } }
    }

    suspend fun saveLocked(
        domain: String?,
        packageName: String?,
        title: String,
        username: String?,
        password: String,
        url: String,
        origin: GeneratedPassword?,
        update: String? = null,
        group: String? = null,
        asNew: Boolean = false,
        viaApp: Boolean = false,
    ): String {
        val created = System.currentTimeMillis()
        if (!lastSpaceKnown) {
            val record = HELD + UUID.randomUUID()
            withContext(Dispatchers.IO) { locked.keep(LockedLogin(record, title, username, password, domain, packageName, url, created, viaApp, held = true)) }
            return record
        }
        val hidden = lastSpaceHidden
        val record = withContext(Dispatchers.IO) {
            core.saveLocked(
                domain,
                packageName,
                title,
                username,
                password,
                origin?.place,
                origin?.domain,
                origin?.packageName,
                origin?.username,
                created.toULong(),
                update,
                group,
                asNew,
                viaApp,
            )
        }
        if (!hidden) {
            withContext(Dispatchers.IO) {
                locked.keep(LockedLogin(record.substringBefore(':'), title, username, password, domain, packageName, url, created))
            }
        }
        return record
    }

    suspend fun matchSave(
        domain: String?,
        packageName: String?,
        viaApp: Boolean,
        title: String,
        username: String?,
        password: String,
        current: String?,
        signup: Boolean,
        changing: Boolean,
        picked: String?,
        asNew: Boolean,
        verified: List<VerifiedHosts> = emptyList(),
    ): SaveMatch = call {
        it.matchSave(domain, packageName, viaApp, title, username, password, current, signup, changing, picked, asNew, verified)
    }

    suspend fun saveLogin(
        domain: String?,
        packageName: String?,
        viaApp: Boolean,
        title: String,
        username: String?,
        password: String,
        current: String?,
        signup: Boolean,
        changing: Boolean,
        picked: String?,
        asNew: Boolean,
        update: String? = null,
        group: String? = null,
        verified: List<VerifiedHosts> = emptyList(),
    ): SavedLogin = changed {
        it.saveLogin(domain, packageName, viaApp, title, username, password, current, signup, changing, picked, asNew, update, group, verified)
    }

    suspend fun discardLocked(record: String) {
        if (record.startsWith(HELD)) forgetHeld(record) else call { it.discardLocked(record) }
    }

    suspend fun keepHeld(draft: LockedLogin): SavedLogin {
        val saved = TesseraAutofillService.saveResult(context, FillTarget(draft.domain, draft.packageName, draft.viaApp), draft.username, draft.password)
        withContext(Dispatchers.IO) {
            locked.remove(listOf(draft.record), if (hiddenOpen) emptyMap() else mapOf(draft.record to saved.id))
            history.forgetPassword(draft.password)
        }
        _held.update { drafts -> drafts.filter { it.record != draft.record } }
        return saved
    }

    suspend fun discardHeld(draft: LockedLogin) = forgetHeld(draft.record)

    private suspend fun forgetHeld(record: String) {
        withContext(Dispatchers.IO) { locked.remove(listOf(record), emptyMap()) }
        _held.update { drafts -> drafts.filter { it.record != record } }
    }

    suspend fun applyPending(notify: Boolean): Int = handleInbox(call { it.applyInbox() }, notify)

    private suspend fun handleInbox(results: List<InboxResult>, notify: Boolean): Int {
        if (results.isEmpty()) return 0
        val applied = results.filter { it.applied }
        val resolved = mutableMapOf<String, String>()
        val drafts = mutableListOf<LockedLogin>()
        results.forEach { result ->
            if (result.applied) {
                result.item?.let { resolved[result.record] = it }
                withContext(Dispatchers.IO) { locked.find(result.record) }?.let { drafts.add(it) }
            }
        }
        withContext(Dispatchers.IO) {
            locked.remove(results.map { it.record }, resolved)
            drafts.forEach { draft -> history.forgetPassword(draft.password) }
        }
        if (notify && applied.isNotEmpty()) _lockedNotice.value = applied
        return applied.size
    }

    private suspend fun nameNetworks() {
        Networks.unnamed(call { it.entries() }).forEach { (entry, network) ->
            runCatching { call { it.update(entry.id, listOf(FieldValue(USERNAME, network, false))) } }
                .onFailure { Diagnostics.log("vault", "could not keep the network name of a Wi-Fi entry", it) }
        }
    }

    @Synchronized
    fun enter() {
        if (!core.isUnlocked()) return
        val now = clock()
        if (_stage.value != Stage.Unlocked) _unlock.value = Random.nextLong()
        sessionLock.enter(now)
        _session.value = null
        _stage.value = Stage.Unlocked
        scheduleLock()
        syncSoon(0)
        backfill?.cancel()
        backfill = scope.launch { backfillApps(null) }
    }

    @Synchronized
    fun enterFill(target: FillTarget) {
        if (!core.isUnlocked()) return
        val now = clock()
        sessionLock.enterFill(target, now)
        _session.value = target
        scheduleLock()
    }

    @Synchronized
    fun isUnlockedFor(target: FillTarget): Boolean {
        checkLock()
        if (!sessionLock.unlocked && sessionLock.session == null) return false
        val open = sessionLock.session ?: return sessionLock.unlocked
        return sessionLock.sameTarget(open, target)
    }

    @Synchronized
    fun isUiUnlocked(): Boolean {
        checkLock()
        return sessionLock.unlocked && sessionLock.session == null
    }

    @Synchronized
    fun inFillSession(): Boolean {
        checkLock()
        return sessionLock.session != null
    }

    @Synchronized
    fun noteUse() {
        if (!sessionLock.unlocked || sessionLock.session != null) return
        sessionLock.noteUse(clock())
        scheduleLock()
    }

    @Synchronized
    fun setLockAfter(mode: LockAfter) {
        val end = sessionLock.setLockAfter(mode, clock())
        if (end != LockEnd.None) {
            Diagnostics.logAnySpace("vault", if (end == LockEnd.Session) "the fill session ended" else "the idle time ended")
            lock()
        }
        scheduleLock()
    }

    @Synchronized
    fun touchSession(target: FillTarget? = null) {
        val end = sessionLock.touchSession(target, clock())
        if (end != LockEnd.None) {
            Diagnostics.logAnySpace("vault", if (end == LockEnd.Session) "the fill session ended" else "the idle time ended")
            lock()
        }
        scheduleLock()
    }

    @Synchronized
    fun hold() {
        sessionLock.hold()
        if (sessionLock.isHeld()) handler.removeCallbacks(lockTimer)
    }

    @Synchronized
    fun release() {
        val end = sessionLock.release(clock())
        if (end != LockEnd.None) {
            Diagnostics.logAnySpace("vault", if (end == LockEnd.Session) "the fill session ended" else "the idle time ended")
            lock()
        }
        if (!sessionLock.isHeld()) {
            if (end == LockEnd.None) checkLock()
            scheduleLock()
        }
    }

    @Synchronized
    fun isHeld(): Boolean = sessionLock.isHeld()

    @Synchronized
    fun checkLock() {
        when (sessionLock.checkLock(clock())) {
            LockEnd.Session -> {
                Diagnostics.logAnySpace("vault", "the fill session ended")
                lock()
            }
            LockEnd.Idle -> {
                Diagnostics.logAnySpace("vault", "the idle time ended")
                lock()
            }
            LockEnd.None -> {}
        }
    }

    @Synchronized
    fun event(left: Boolean = false, screenOff: Boolean = false, manual: Boolean = false, restart: Boolean = false, opened: Boolean = false) {
        val end = sessionLock.event(left, screenOff, manual, restart, opened, clock())
        when (end) {
            LockEnd.Session -> {
                Diagnostics.logAnySpace("vault", "the fill session ended")
                lock()
            }
            LockEnd.Idle -> {
                Diagnostics.logAnySpace("vault", "locked by the setting")
                lock()
            }
            LockEnd.None -> {}
        }
    }

    private fun scheduleLock() {
        handler.removeCallbacks(lockTimer)
        if (sessionLock.isHeld()) return
        val now = clock()
        val deadline = sessionLock.deadline(now) ?: return
        handler.postDelayed(lockTimer, (deadline - now).coerceAtLeast(0L))
    }

    private fun sameTarget(open: FillTarget, requested: FillTarget): Boolean =
        fillSameTarget(open.domain, open.packageName, requested.domain, requested.packageName)

    private fun isOpen(): Boolean {
        checkLock()
        return sessionLock.unlocked || sessionLock.session != null
    }

    fun refreshApp(packageName: String) {
        if (_stage.value != Stage.Unlocked) return
        Apps.invalidate(packageName)
        scope.launch { backfillApps(packageName.trim().lowercase()) }
    }

    private suspend fun backfillApps(only: String?) {
        val quiet = hiddenOpen
        try {
            Apps.backfill(context, this, _entries.value, only)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (!quiet) Diagnostics.log("vault", "could not remember app names and icons", error)
        }
    }

    suspend fun checkTotp(text: String) = stateless { it.checkTotp(text) }

    suspend fun keySecret(): ByteArray = call { it.keySecret() }

    /** Test seam: closes the core behind the vault's back so the Locked forget path can be exercised. */
    internal fun lockCoreForTest() {
        core.lock()
    }

    @Synchronized
    fun lock() {
        pendingSync?.cancel()
        backfill?.cancel()
        backfill = null
        handler.removeCallbacks(lockTimer)
        _session.value = null
        sessionLock.lock()
        core.lock()
        history.forgetMemory()
        forget()
    }

    suspend fun reload() {
        val hidden = hiddenOpen
        openings.clear()
        val (entries, groups) = call { it.entries() to it.groups() }
        _newerFormat.value = runCatching { call { it.newerFormat() } }.getOrDefault(false)
        _hiddenInfo.value = runCatching { call { it.hiddenStatus() } }.getOrNull()
        val shown = visible(entries)
        _entries.value = shown
        val shownGroups = visible(groups, entries)
        _groups.value = shownGroups
        _loaded.value = true
        if (!hidden && !hiddenOpen) {
            val endings = shown.filter { it.kind == Kind.CARD && it.trashed == null }.mapNotNull { card ->
                runCatching { call { it.item(card.id) }.fields.firstOrNull { it.name == CARD_NUMBER }?.value }.getOrNull()?.let { card.id to maskedValue(CARD_NUMBER, it) }
            }.toMap()
            withContext(Dispatchers.IO) { runCatching { index.save(shown, shownGroups, endings) } }
        }
        refreshGenerated()
    }

    private suspend fun refreshGenerated() {
        val local = withContext(Dispatchers.IO) { history.fromThisPhoneOnly() }
        local.forEach { old ->
            runCatching { call { it.keepGenerated(old.password, old.domain, old.packageName, old.username, old.created.toULong()) } }
                .onFailure { Diagnostics.log("vault", "could not move a generated password into the vault", it) }
        }
        val kept = call { it.generated() }.map { GeneratedPassword(it.id, it.password, it.domain, it.packageName, it.created.toLong(), it.username, it.place) }
        withContext(Dispatchers.IO) { history.replace(kept) }
    }

    suspend fun refreshGeneratedList() {
        if (!core.isUnlocked()) return
        runCatching { refreshGenerated() }.onFailure { Diagnostics.log("vault", "could not refresh the generated passwords", it) }
    }

    suspend fun keepGenerated(password: String, domain: String?, packageName: String?, username: String?): String {
        val name = username?.trim()?.takeIf(String::isNotEmpty)
        if (!core.isUnlocked()) return withContext(Dispatchers.IO) { history.keep(password, domain, packageName, name) }
        val id = call { it.keepGenerated(password, domain, packageName, name, null) }
        refreshGenerated()
        syncSoon(SYNC_DELAY_MILLIS)
        return id
    }

    suspend fun forgetGenerated(id: String) {
        call { it.forgetGenerated(id) }
        refreshGenerated()
        syncSoon(SYNC_DELAY_MILLIS)
    }

    suspend fun noteGeneratedUsername(domain: String?, packageName: String?, username: String) {
        val name = username.trim().takeIf { it.isNotEmpty() } ?: return
        if (!isOpen()) return
        val recent = withContext(Dispatchers.IO) {
            history.recent(domain, packageName) ?: history.load().firstOrNull { kept ->
                kept.username.isNullOrEmpty() && System.currentTimeMillis() - kept.created < GeneratedPasswords.SIGNUP_MILLIS &&
                    ((domain != null && kept.domain == domain) || (packageName != null && kept.packageName == packageName))
            }
        } ?: return
        if (recent.username == name) return
        call { it.nameGenerated(recent.id, name) }
        refreshGenerated()
    }

    fun cachedOpening(id: String): ItemOpening? = openings[id]

    suspend fun preloadItem(id: String): ItemOpening? = runCatching {
        val loaded = item(id)
        val fresh = if (loaded.entry.hasTotp) runCatching { totp(id) } else null
        ItemOpening(loaded, fresh).also { openings[id] = it }
    }.getOrNull()

    suspend fun item(id: String): ItemDetails {
        val item = call { it.item(id) }
        val entry = visible(listOf(item.entry)).singleOrNull() ?: throw TesseraException.NotFound()
        return item.copy(entry = entry)
    }

    suspend fun search(entries: List<Entry>, query: String, labels: List<TagLabel>, now: Long): List<Entry> =
        try {
            call {
                searchHook?.invoke()
                it.searchEntries(entries, query, labels, now.toULong())
            }
        } catch (error: TesseraException.Locked) {
            throw error
        } catch (error: TesseraException.Rekeyed) {
            throw error
        } catch (error: Throwable) {
            Diagnostics.log("vault", "could not search the entries", error)
            throw error
        }

    suspend fun app(packageName: String): uniffi.tessera.AppInfo? =
        if (!isOpen()) null else runCatching { call { it.app(packageName) } }.getOrNull()

    suspend fun rememberApp(packageName: String, name: String, icon: ByteArray?): Boolean {
        if (!isOpen()) return false
        val saved = runCatching { call { it.rememberApp(packageName, name, icon) } }.getOrDefault(false)
        if (saved) syncSoon(SYNC_DELAY_MILLIS)
        return saved
    }

    suspend fun websiteIcon(host: String): WebsiteIconInfo? =
        if (!isOpen()) null else runCatching { call { it.websiteIcon(host) } }.getOrNull()

    suspend fun rememberWebsiteIcon(host: String, icon: ByteArray, quality: String): Boolean {
        if (!isOpen()) return false
        val saved = runCatching { call { it.rememberWebsiteIcon(host, icon, quality) } }.getOrDefault(false)
        if (saved) syncSoon(SYNC_DELAY_MILLIS)
        return saved
    }

    fun markUsed(id: String) {
        if (!isOpen() || _entries.value.none { it.id == id }) return
        val quiet = hiddenOpen
        scope.launch {
            runCatching {
                call { it.markUsed(id) }
                reload()
            }.onFailure { if (!quiet) Diagnostics.log("vault", "could not remember that an entry was used", it) }
        }
    }

    suspend fun totp(id: String): Code = call { it.totp(id) }

    suspend fun totpDestination(text: String): TotpDestination = call { it.totpDestination(text) }

    suspend fun history(id: String): List<Version> = call { it.history(id) }

    suspend fun trashed(): List<Entry> = visible(call { it.trashed() })

    suspend fun health(): PasswordHealth = call { it.health() }

    suspend fun generate(style: Style, length: Int): String = stateless { it.generate(style, length.toUInt()) }

    suspend fun generate(): String {
        val (style, length) = settings.values.first().generator()
        return generate(style, length)
    }

    suspend fun generateForSignup(): String {
        val (style, length) = settings.values.first().signupGenerator()
        return generate(style, length)
    }

    suspend fun attachment(id: String, attachment: AttachmentInfo): ByteArray {
        val first = runCatching { call { it.attachment(id, attachment.id) } }
        val error = first.exceptionOrNull()
        if (error !is TesseraException.Invalid || error.detail != FILE_NOT_DOWNLOADED) return first.getOrThrow()
        syncing.withLock {
            beforeSync?.invoke()
            val result = exchange(only = attachment.id)
            handleInbox(result.inbox, notify = false)
            if (result.received > 0u && core.isUnlocked()) reload()
            Diagnostics.log("sync", "attachment ${attachment.id}: ${result.files} files, peers=${result.peers}, failures=${result.failures}")
            if (result.files > 0u) {
                val now = System.currentTimeMillis()
                settings.setLastSync(now)
                settings.setLastFetch(now)
                _sync.update { if (it.running) it else it.copy(last = now, error = null) }
            }
        }
        return call { it.attachment(id, attachment.id) }
    }

    suspend fun create(kind: Kind, fields: List<FieldValue>, group: String?): String = changed { it.create(kind, fields, group) }

    suspend fun update(id: String, fields: List<FieldValue>, group: String?) = changed {
        it.update(id, fields)
        it.moveTo(id, group)
    }

    suspend fun updateLoaded(id: String, revision: String, fields: List<FieldValue>, group: String?) = changed {
        it.updateLoaded(id, revision, fields)
        it.moveTo(id, group)
    }

    suspend fun signPasskey(id: String, credentialId: String?, request: String, caller: PasskeyCaller): String = call { it.signPasskey(id, credentialId, request, caller) }

    suspend fun removePasskey(id: String, credentialId: String) = call { it.removePasskey(id, credentialId) }

    suspend fun namePasskey(id: String, credentialId: String, label: String) = call { it.namePasskey(id, credentialId, label) }

    suspend fun createPasskey(request: String, caller: PasskeyCaller): CreatedPasskey = changed { it.createPasskey(request, caller) }

    suspend fun markTask(id: String, revision: String, line: Int, done: Boolean) = changed { it.markTask(id, revision, line.toUInt(), done) }

    suspend fun moveTo(id: String, group: String?) = changed { it.moveTo(id, group) }

    suspend fun moveAll(moves: Map<String, String?>): Int {
        val inputs = moves.map { (id, group) -> MoveInput(id, group) }
        return changed { it.moveEach(inputs).toInt() }
    }

    suspend fun moveMany(ids: List<String>, group: String?): Int = changed { it.moveMany(ids, group).toInt() }

    suspend fun trash(id: String) = changed { it.trash(id) }

    suspend fun trashMany(ids: List<String>): Int = changed { it.trashMany(ids).toInt() }

    suspend fun restore(id: String) = changed { it.restore(id) }

    suspend fun restoreMany(ids: List<String>): Int = changed { it.restoreMany(ids).toInt() }

    suspend fun purge(id: String) = changed { it.purge(id) }

    suspend fun purgeMany(ids: List<String>): Int = changed { it.purgeMany(ids).toInt() }

    suspend fun revert(id: String, version: Version) = changed { it.revert(id, version) }

    suspend fun createGroup(name: String): String = changed { it.createGroup(name) }

    suspend fun renameGroup(id: String, name: String) = changed { it.renameGroup(id, name) }

    suspend fun moveGroup(id: String, index: Int) = changed { it.moveGroup(id, index.toUInt()) }

    suspend fun deleteGroup(id: String, target: DeletionTarget = DeletionTarget.Move(null)): Int =
        changed { it.deleteGroup(id, target is DeletionTarget.Trash, (target as? DeletionTarget.Move)?.group).toInt() }

    suspend fun restoreGroup(name: String, ids: List<String>): String = changed { it.restoreGroup(name, ids) }

    suspend fun checkPassword(password: String) = call { it.checkPassword(password) }

    suspend fun throttleSeconds(): Int = call { it.throttleSeconds().toInt() }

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
            val _ = runCatching { syncNow() }
        }
    }

    suspend fun syncNow(manual: Boolean = false): SyncResult = syncing.withLock {
        if (manual) _sync.update { it.copy(running = true) }
        try {
            beforeSync?.invoke()
            val result = exchange(files = link() == Link.Unmetered)
            if (core.isUnlocked()) handleInbox(result.inbox, notify = false)
            Diagnostics.logAnySpace("sync", "with ${result.peers} devices: ${result.received} received, ${result.sent} sent, ${result.files} files, failures=${result.failures}")
            val now = System.currentTimeMillis()
            settings.setLastSync(now)
            settings.setLastFetch(now)
            _sync.value = SyncState(running = false, last = now, error = null, offline = result.offline, waiting = result.waiting)
            if (core.isUnlocked()) reload()
            result
        } catch (cancelled: CancellationException) {
            _sync.update { it.copy(running = false) }
            throw cancelled
        } catch (error: Throwable) {
            val away = error is NoPeers || error is TesseraException.Network
            val line = "failed: ${error.message ?: error.javaClass.simpleName}"
            if (away) Diagnostics.logAnySpace("sync", line) else Diagnostics.log("sync", line)
            _sync.update { it.copy(running = false, error = if (away) null else describe(context, error), offline = (error as? NoPeers)?.offline ?: it.offline, waiting = (error as? NoPeers)?.waiting ?: it.waiting) }
            throw error
        } finally {
            retryWhileWaiting()
        }
    }

    private fun retryWhileWaiting() {
        if (retrying?.isActive == true) return
        retrying = scope.launch {
            var pause = FIRST_RETRY_MILLIS
            while (_sync.value.waiting.isNotEmpty() && _stage.value == Stage.Unlocked) {
                delay(pause)
                pause = (pause * 2).coerceAtMost(LAST_RETRY_MILLIS)
                val _ = runCatching { syncNow() }
            }
        }
    }

    private fun shareNewcomer(known: Set<String>, millis: Long) {
        arrival?.cancel()
        arrival = scope.launch {
            withTimeoutOrNull(millis) {
                while (devices().all { it.fingerprint in known }) delay(ARRIVAL_POLL_MILLIS)
                val _ = runCatching { syncNow() }
            }
        }
    }

    suspend fun fetch(): Int = syncing.withLock {
        beforeSync?.invoke()
        val result = exchange(background = true, files = true)
        val now = System.currentTimeMillis()
        settings.setLastSync(now)
        settings.setLastFetch(now)
        _sync.update { if (it.running) it else it.copy(last = now, error = null, offline = result.offline, waiting = result.waiting) }
        if (result.received > 0u && core.isUnlocked()) reload()
        result.received.toInt()
    }

    private suspend fun exchange(background: Boolean = false, files: Boolean = true, only: String? = null): SyncResult {
        val others = call { it.peers() }.filter { !it.`this` }
        val first = reach(others.filter { it.desktop }, files, only = only)
        val complete = first != null && first.peers > 0u && (only == null || first.files > 0u)
        val result = if (complete) {
            first!!
        } else {
            val second = reach(others.filter { !it.desktop }, files = files, listed = !background, only = only)
            when {
                first == null -> second ?: throw NoPeers(others.map { it.name }.distinct())
                second == null -> first
                else -> first + second
            }
        }
        if (result.peers == 0u) {
            Diagnostics.logAnySpace("sync", "nobody reachable: ${result.failures}")
            throw NoPeers(others.map { it.name }.distinct() - result.waiting.toSet(), result.waiting)
        }
        return result
    }

    internal suspend fun reach(peers: List<PeerInfo>, files: Boolean = true, listed: Boolean = true, only: String? = null): SyncResult? {
        val known = if (listed) resolve(peers) else emptyList()
        val first = if (known.isEmpty()) null else network { if (only != null) it.syncFile(known, only) else it.syncWithFiles(known, files) }
        val missing = peers.filter { peer -> peer.fingerprint !in first?.reached.orEmpty() }
        if (missing.isEmpty() || Addresses.wifi(context) == null) return first
        val found = nearby.find(missing.map { it.fingerprint }.toSet())
        val targets = missing.mapNotNull { peer -> found[peer.fingerprint]?.let { Target(peer.fingerprint, peer.name, it) } }
        if (targets.isEmpty()) return first
        Diagnostics.logAnySpace("sync", "found ${targets.size} devices nearby at new addresses")
        val second = network { if (only != null) it.syncFile(targets, only) else it.syncWithFiles(targets, files) }
        return first?.let { it + second } ?: second
    }

    suspend fun reachable(peers: List<PeerInfo>, found: Map<String, String>): Map<String, String> = coroutineScope {
        peers.filter { !it.`this` }.map { peer ->
            async {
                val candidates = (listOfNotNull(found[peer.fingerprint]) + peer.addresses.mapNotNull { Addresses.resolve(it) }).distinct()
                candidates.firstOrNull { address -> network { it.reachable(Target(peer.fingerprint, peer.name, address)) } }?.let { peer.fingerprint to it }
            }
        }.awaitAll().filterNotNull().toMap()
    }

    private suspend fun resolve(peers: List<PeerInfo>): List<Target> {
        val local = Addresses.wifi(context) != null
        return peers.flatMap { peer -> peer.addresses.mapNotNull { address -> Addresses.resolve(address, local)?.let { Target(peer.fingerprint, peer.name, it) } } }
    }

    suspend fun anyoneReachable(): Boolean =
        Addresses.wifi(context) != null || resolve(call { it.peers() }.filter { !it.`this` }).isNotEmpty()

    suspend fun changePassword(current: String, new: String) {
        network { it.changePassword(current, new) }
        settings.setDeviceRemoved(false)
        reload()
        syncSoon(0)
    }

    suspend fun createHiddenSpaceOpen(hidden: String) {
        network { it.createHiddenSpaceOpen(hidden) }
        reload()
        syncSoon(0)
    }

    suspend fun deleteHiddenSpace(password: String): Boolean = withContext(NonCancellable) {
        val closed = network { it.deleteHiddenSpace(password) }
        if (closed) {
            forget()
            lastSpaceHidden = false
            lastSpaceKnown = false
            history.keepSaved()
            _stage.value = Stage.Locked
        } else {
            reload()
            _hiddenInfo.value = runCatching { call { it.hiddenStatus() } }.getOrNull()
        }
        scope.launch { runCatching { syncNow() } }
        closed
    }

    suspend fun registerPush(token: String) {
        call { it.setPushToken(token) }
    }

    suspend fun relayCode(code: SmsCode) {
        val targets = resolve(call { it.peers() }.filter { !it.`this` && it.desktop })
        if (targets.isEmpty() || network { it.relayCode(targets, code.code, code.app ?: code.sender) } == 0u) throw NoPeers()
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
        if (!hiddenOpen) serve(host)
        val known = devices().map { it.fingerprint }.toSet()
        return call { it.invite(name) }.also { shareNewcomer(known, it.expires.toLong() - System.currentTimeMillis()) }
    }

    suspend fun serve(host: String) {
        serving.withLock {
            val address = network { it.serve(host) }
            Addresses.split(address)?.let { (_, port) -> nearby.announce(core.fingerprint(), port) }
        }
    }

    suspend fun stopServing() {
        serving.withLock {
            nearby.withdraw()
            network { it.stopServing() }
        }
    }

    suspend fun needsRecovery(): Boolean = call { it.needsRecovery() }

    suspend fun recover(password: String): Int {
        val recovered = call { it.recover(password) }.toInt()
        reload()
        syncSoon(0)
        return recovered
    }

    fun isPaired(): Boolean = _stage.value != Stage.Unpaired

    companion object {
        private const val HELD = "held-"
        private const val SYNC_DELAY_MILLIS = 1_500L
        private const val FIRST_RETRY_MILLIS = 2_000L
        private const val LAST_RETRY_MILLIS = 60_000L
        private const val ARRIVAL_POLL_MILLIS = 1_000L
        private const val GUEST_MILLIS = 600_000L
        private const val RESET_SYNC_MILLIS = 15_000L
        private const val JOIN_FAREWELL_MILLIS = 10_000L
        private const val FILE_NOT_DOWNLOADED = "the file is not downloaded yet, sync this device with another one"
    }
}
