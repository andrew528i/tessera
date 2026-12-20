package dev.panzer.tessera

import dev.panzer.tessera.autofill.MatchResult
import dev.panzer.tessera.autofill.SaveDestination
import dev.panzer.tessera.autofill.SaveDestinations
import dev.panzer.tessera.autofill.SavedOutcomes
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.LockEnd
import dev.panzer.tessera.data.VaultLock
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.USERNAME
import dev.panzer.tessera.ui.PASSWORD
import dev.panzer.tessera.ui.URLS
import dev.panzer.tessera.ui.NOTES
import dev.panzer.tessera.ui.kindFields
import dev.panzer.tessera.ui.screens.CustomField
import dev.panzer.tessera.ui.screens.EditDraft
import dev.panzer.tessera.ui.screens.EditDrafts
import dev.panzer.tessera.ui.screens.EditRules
import java.io.File
import java.util.Random
import kotlin.math.max
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Field
import uniffi.tessera.FieldValue
import uniffi.tessera.GroupInfo
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.LockAfter
import uniffi.tessera.SaveResult
import uniffi.tessera.Tag

class ScenarioControlTest {
    private val values = listOf("", "Mail", "Work", "Почта", "البنك", "🔐 key", "long", "alice", "bob", "ALICE", "pass-1", "pass-2", "secret-старый", "line one\nline two", "a\u200d👩\u200d👧")
    private fun text(index: Int): String = if (values[index % values.size] == "long") "x".repeat(300) else values[index % values.size]
    private val sites = listOf("shop.test", "bank.test", "mail.test")

    private class VaultFailure(message: String) : Exception(message)
    private class ConflictFailure : Exception("conflict")
    private class DuplicateFailure(val id: String) : Exception("duplicate")

    private data class VEntry(
        var kind: Kind,
        val fields: LinkedHashMap<String, String> = LinkedHashMap(),
        var group: String? = null,
        var revision: String = "0",
        val history: MutableList<Map<String, String>> = mutableListOf(),
    )

    private inner class FakeVault {
        val entries = LinkedHashMap<String, VEntry>()
        val groups = LinkedHashMap<String, String>()
        var nextId = 1
        var nextGroup = 1
        var lastChanges: List<FieldValue> = emptyList()
        var lastOutcome: SavedOutcomes.Kind? = null
        var lastSavedTitle: String? = null

        private fun identity(kind: Kind, fields: Map<String, String>, self: String?): Triple<Kind, String, String> =
            Triple(kind, fields[TITLE].orEmpty().trim().lowercase(), if (kind == Kind.LOGIN) fields[USERNAME].orEmpty().trim().lowercase() else "")

        private fun checkDuplicate(id: String?, kind: Kind, fields: Map<String, String>) {
            val wanted = identity(kind, fields, id)
            entries.entries.firstOrNull { (key, entry) -> key != id && identity(entry.kind, entry.fields, key) == wanted }?.let { throw DuplicateFailure(it.key) }
        }

        private fun apply(entry: VEntry, changes: List<FieldValue>, group: String?) {
            val oldFields = LinkedHashMap(entry.fields)
            val oldGroup = entry.group
            changes.forEach { change ->
                val value = change.value
                if (value == null) entry.fields.remove(change.name) else entry.fields[change.name] = value
            }
            entry.group = group
            val fieldsChanged = entry.fields != oldFields
            val groupChanged = entry.group != oldGroup
            if (fieldsChanged || groupChanged) {
                if (fieldsChanged && oldFields.isNotEmpty() && entry.history.lastOrNull() != oldFields) entry.history.add(oldFields)
                if (entry.history.size > 10) entry.history.removeAt(0)
                entry.revision = (entry.revision.toIntOrNull() ?: 0).plus(1).toString()
            }
        }

        fun create(kind: Kind, changes: List<FieldValue>, group: String?): String {
            lastChanges = changes
            val fields = LinkedHashMap<String, String>()
            changes.forEach { change ->
                val value = change.value
                if (value != null) fields[change.name] = value
            }
            checkDuplicate(null, kind, fields)
            val id = "entry-${nextId++}"
            val entry = VEntry(kind, fields, group, "1")
            entries[id] = entry
            lastOutcome = SavedOutcomes.Kind.Created
            lastSavedTitle = fields[TITLE].orEmpty()
            return id
        }

        fun updateLoaded(id: String, revision: String, changes: List<FieldValue>, group: String?) {
            lastChanges = changes
            val entry = entries[id] ?: throw VaultFailure("missing entry")
            if (revision != entry.revision) throw ConflictFailure()
            val candidate = LinkedHashMap(entry.fields)
            changes.forEach { change ->
                val value = change.value
                if (value == null) candidate.remove(change.name) else candidate[change.name] = value
            }
            checkDuplicate(id, entry.kind, candidate)
            apply(entry, changes, group)
            lastOutcome = SavedOutcomes.Kind.UpdatedPassword
            lastSavedTitle = entry.fields[TITLE].orEmpty()
        }

        fun item(id: String): ItemDetails {
            val entry = entries[id] ?: throw VaultFailure("missing entry")
            val fields = entry.fields.map { (name, value) -> Field(name, value, name == PASSWORD || name == "totp") }
            val fieldMap = entry.fields
            val urls = fieldMap[URLS].orEmpty().lines().filter { it.isNotBlank() }
            val itemEntry = Entry(
                id = id,
                kind = entry.kind,
                title = fieldMap[TITLE].orEmpty(),
                username = fieldMap[USERNAME]?.takeIf { it.isNotEmpty() },
                urls = urls,
                groupId = entry.group,
                groupName = entry.group?.let { groups[it] },
                hasPassword = fieldMap.containsKey(PASSWORD),
                hasTotp = fieldMap.containsKey("totp"),
                totpPeriod = null,
                attachments = 0u,
                modified = 0u,
                trashed = null,
                used = null,
                tags = emptyList(),
            )
            return ItemDetails(itemEntry, fields, emptyList(), entry.history.size.toUInt(), entry.revision)
        }

        fun snapshot(): Map<String, Map<String, String>> = entries.mapValues { LinkedHashMap(it.value.fields) }
    }

    private data class OpenEditor(val key: String, val id: String?, val window: Int, var draft: EditDraft)

    private data class ModelEntry(val kind: Kind, val fields: MutableMap<String, String>, val history: MutableList<Map<String, String>> = mutableListOf())

    private inner class EditorWorld(seed: Long) {
        val random = Random(seed)
        val vault = FakeVault()
        val model = LinkedHashMap<String, ModelEntry>()
        val editors = mutableMapOf<Int, OpenEditor>()
        val drafts = mutableMapOf<String, EditDraft>()
        val story = mutableListOf<String>()
        var locked = false
        var savedOutcomes = mutableListOf<Pair<SavedOutcomes.Kind, String>>()
        var conflicts = 0
        var duplicates = 0
        var steps = 0
        var lastError: String? = null

        init {
            for (i in 1..100) {
                EditDrafts.clear("edit:entry-$i")
                EditDrafts.clear("quick:entry-$i")
                for (kind in Kind.entries) {
                    EditDrafts.clear("new:main:${kind.name}:$i")
                    EditDrafts.clear("new:quick:${kind.name}:$i")
                }
            }
        }

        fun cloneForCheck(): Pair<Map<String, Map<String, String>>, Map<String, Map<String, String>>> =
            vault.snapshot() to model.mapValues { it.value.fields.toMap() }

        fun modelDraftKey(window: Int, id: String?): String = if (id != null) "${if (window == 0) "edit" else "quick"}:$id" else "new:${window}:${editors.size}:${vault.nextId}"

        fun open(slot: Int, id: String?, window: Int, kind: Kind) {
            if (locked) throw VaultFailure("cannot open an editor while locked")
            if (editors.containsKey(slot)) closeSlot(slot, saveDraft = true)
            story.add("open slot $slot ${if (id == null) "a new ${kind.name.lowercase()}" else "entry $id"} in window $window")
            val key = if (id != null) "${if (window == 0) "edit" else "quick"}:$id" else "new:${if (window == 0) "main" else "quick"}:${kind.name}:${vault.nextId}"
            if (id == null) {
                val restored = drafts[key] ?: EditDrafts.get(key)
                val draft = restored ?: EditDraft(
                    title = "", values = emptyMap(), baseline = emptyMap(), original = emptyMap(),
                    custom = emptyList(), originalFields = emptyList(), originalCustom = emptyList(), passkeyFields = emptyList(),
                    passkey = null, dropPasskey = false, group = null, originalGroup = null, kind = kind, tags = emptyList(),
                    revision = "", loaded = true,
                )
                editors[slot] = OpenEditor(key, null, window, draft)
                drafts.remove(key)
                EditDrafts.clear(key)
            } else {
                val item = vault.item(id)
                val restored = drafts[key] ?: EditDrafts.get(key)
                val merged = EditRules.apply(restored, item, merge = restored != null)
                if (restored != null) verifyRestored(restored, merged)
                editors[slot] = OpenEditor(key, id, window, merged)
                drafts.remove(key)
                EditDrafts.clear(key)
            }
            lastError = null
        }

        private fun verifyRestored(restored: EditDraft, merged: EditDraft) {
            if (restored.title.trim() != restored.baseline[TITLE].orEmpty().trim()) {
                assertEquals("restored draft lost typed title", restored.title, merged.title)
            }
            kindFields.getValue(restored.kind).forEach { spec ->
                val name = spec.name
                val value = restored.values[name].orEmpty()
                val before = restored.baseline[name].orEmpty()
                val edited = if (spec.multiline) value.trimEnd() != before.trimEnd() else value.trim() != before.trim()
                if (edited) assertEquals("restored draft lost typed $name", value, merged.values[name].orEmpty())
            }
        }

        private fun closeSlot(slot: Int, saveDraft: Boolean) {
            val open = editors.remove(slot) ?: return
            if (saveDraft && EditRules.dirty(open.draft)) {
                drafts[open.key] = open.draft
                EditDrafts.save(open.key, open.draft)
            } else {
                drafts.remove(open.key)
                EditDrafts.clear(open.key)
            }
        }

        fun type(slot: Int, field: String, value: String) {
            val open = editors[slot] ?: throw VaultFailure("no editor in slot $slot")
            story.add("type $field = ${value.take(40).replace("\n", " ")} in slot $slot")
            open.draft = if (field == TITLE) open.draft.copy(title = value) else open.draft.copy(values = open.draft.values + (field to value))
        }

        fun cancel(slot: Int) {
            val open = editors[slot] ?: throw VaultFailure("no editor in slot $slot")
            story.add("cancel slot $slot")
            drafts.remove(open.key)
            EditDrafts.clear(open.key)
            editors.remove(slot)
        }

        fun lock() {
            story.add("lock")
            locked = true
            val slots = editors.keys.toList()
            slots.forEach { slot -> closeSlot(slot, saveDraft = true) }
        }

        fun unlock() {
            story.add("unlock")
            locked = false
        }

        fun save(slot: Int) {
            val open = editors[slot] ?: throw VaultFailure("no editor in slot $slot")
            story.add("save slot $slot")
            val draft = open.draft
            if (open.id != null && !EditRules.dirty(draft, pendingGroup = false)) {
                editors.remove(slot)
                EditDrafts.clear(open.key)
                drafts.remove(open.key)
                return
            }
            if (open.id == null && EditRules.empty(draft)) {
                lastError = "add something"
                return
            }
            if (open.id != null && !draft.loaded) return
            val fallback = draft.values[URLS].orEmpty().lines().firstOrNull { it.isNotBlank() }?.let { Target(it, null) }
                ?.domain?.removePrefix("www.")?.substringBefore('.')?.replaceFirstChar { it.uppercase() }
                ?: draft.values[USERNAME]?.trim()?.takeIf { it.isNotEmpty() }
                ?: draft.kind.name.lowercase().replaceFirstChar { it.uppercase() }
            val fields = EditRules.changes(draft, open.id, fallback)
            lastError = null
            try {
                if (open.id == null) {
                    val id = vault.create(draft.kind, fields, draft.group)
                    val modelEntry = ModelEntry(draft.kind, LinkedHashMap())
                    applyToModel(modelEntry, fields, draft.group)
                    model[id] = modelEntry
                    verifySaved(open, id, fallback)
                    savedOutcomes.add(SavedOutcomes.Kind.Created to (modelEntry.fields[TITLE].orEmpty()))
                    editors.remove(slot)
                    EditDrafts.clear(open.key)
                    drafts.remove(open.key)
                } else {
                    vault.updateLoaded(open.id, draft.revision, fields, draft.group)
                    val modelEntry = model[open.id] ?: throw VaultFailure("model lost ${open.id}")
                    applyToModel(modelEntry, fields, draft.group)
                    verifySaved(open, open.id, fallback)
                    savedOutcomes.add(SavedOutcomes.Kind.UpdatedPassword to (modelEntry.fields[TITLE].orEmpty()))
                    editors.remove(slot)
                    EditDrafts.clear(open.key)
                    drafts.remove(open.key)
                }
            } catch (conflict: ConflictFailure) {
                conflicts++
                lastError = "conflict"
                editors[slot] = open
            } catch (duplicate: DuplicateFailure) {
                duplicates++
                lastError = "duplicate:${duplicate.id}"
            }
        }

        private fun verifySaved(open: OpenEditor, id: String, fallbackTitle: String) {
            val draft = open.draft
            val actual = vault.entries[id]?.fields ?: throw VaultFailure("saved entry $id is missing")
            val finalTitle = draft.title.trim().ifEmpty { fallbackTitle }
            if (open.id == null || finalTitle != draft.baseline[TITLE].orEmpty().trim()) {
                assertEquals("saved title lost typed value", finalTitle, actual[TITLE].orEmpty())
            }
            kindFields.getValue(draft.kind).forEach { spec ->
                val name = spec.name
                val raw = draft.values[name].orEmpty()
                val now = if (spec.multiline) raw.trimEnd() else raw.trim()
                val beforeRaw = draft.baseline[name].orEmpty()
                val was = if (spec.multiline) beforeRaw.trimEnd() else beforeRaw.trim()
                if (open.id == null) {
                    if (now.isNotEmpty()) assertEquals("saved field $name lost typed value", now, actual[name].orEmpty())
                } else if (now != was) {
                    if (now.isEmpty()) {
                        assertFalse("field $name was cleared on purpose but still present", actual.containsKey(name))
                    } else {
                        assertEquals("saved field $name lost typed value", now, actual[name].orEmpty())
                    }
                }
            }
        }

        private fun applyToModel(entry: ModelEntry, fields: List<FieldValue>, group: String?) {
            val old = LinkedHashMap(entry.fields)
            fields.forEach { change ->
                val value = change.value
                if (value == null) entry.fields.remove(change.name) else entry.fields[change.name] = value
            }
            val content = entry.fields.filterValues { it.isNotEmpty() }
            if (content != old && old.isNotEmpty() && entry.history.lastOrNull() != old) entry.history.add(old)
            if (entry.history.size > 10) entry.history.removeAt(0)
        }

        fun check() {
            assertEquals("entry count", model.size, vault.entries.size)
            model.forEach { (id, entry) ->
                val actual = vault.entries[id] ?: throw VaultFailure("entry $id missing in vault")
                assertEquals("entry $id kind", entry.kind, actual.kind)
                assertEquals("entry $id fields", entry.fields.filterValues { it.isNotEmpty() }, LinkedHashMap(actual.fields))
            }
            vault.entries.forEach { (id, _) -> assertTrue("unexpected entry $id", model.containsKey(id)) }
            assertTrue("outcomes must be new or update only", savedOutcomes.all { it.first == SavedOutcomes.Kind.Created || it.first == SavedOutcomes.Kind.UpdatedPassword })
            if (locked) assertTrue("locked with open editors", editors.isEmpty())
        }
    }

    private fun runEditorChain(seed: Long, actions: List<Int>): String? {
        val world = EditorWorld(seed)
        actions.forEachIndexed { index, action ->
            try {
                when (action % 13) {
                    0 -> if (!world.locked) {
                        val slot = world.random.nextInt(2)
                        val id = world.vault.entries.keys.toList().let { if (it.isEmpty() || world.random.nextBoolean()) null else it[world.random.nextInt(it.size)] }
                        world.open(slot, id, world.random.nextInt(2), listOf(Kind.LOGIN, Kind.NOTE, Kind.CARD, Kind.SSH)[world.random.nextInt(4)])
                    }
                    1, 2, 3, 4 -> if (!world.locked && world.editors.isNotEmpty()) {
                        val slot = world.editors.keys.toList().let { it[world.random.nextInt(it.size)] }
                        val open = world.editors[slot]!!
                        val field = if (world.random.nextInt(4) == 0) TITLE else listOf(USERNAME, PASSWORD, URLS, NOTES)[world.random.nextInt(4)]
                        val value = text(world.random.nextInt(values.size))
                        world.type(slot, field, value)
                    }
                    5, 6 -> if (world.editors.isNotEmpty()) {
                        val slot = world.editors.keys.toList().let { it[world.random.nextInt(it.size)] }
                        world.save(slot)
                        val outcome = world.vault.lastOutcome
                        if (outcome != null && world.vault.lastOutcome != null) {
                            if (world.lastError == null) {
                                val entry = world.vault.entries.values.lastOrNull()
                                assertNotNull(entry)
                                assertTrue(entry!!.fields[TITLE] != null)
                            }
                        }
                    }
                    7 -> if (world.editors.isNotEmpty()) {
                        val slot = world.editors.keys.toList().let { it[world.random.nextInt(it.size)] }
                        world.cancel(slot)
                    }
                    8 -> {
                        if (!world.locked) world.lock()
                    }
                    9 -> if (world.locked) world.unlock()
                    10 -> if (!world.locked && world.vault.entries.isNotEmpty()) {
                        val slot = world.random.nextInt(2)
                        val id = world.vault.entries.keys.elementAt(world.random.nextInt(world.vault.entries.size))
                        world.open(slot, id, world.random.nextInt(2), world.vault.entries[id]!!.kind)
                    }
                    11 -> if (!world.locked && world.vault.entries.isNotEmpty() && world.editors.isNotEmpty()) {
                        val slot = world.editors.keys.first()
                        val open = world.editors[slot]!!
                        val before = world.vault.snapshot()
                        world.type(slot, PASSWORD, text(10 + world.random.nextInt(2)))
                        world.save(slot)
                        val after = world.vault.snapshot()
                        val changed = before.keys.filter { before[it] != after[it] }
                        assertTrue("more than one entry changed: $changed", changed.size <= 1)
                    }
                    12 -> if (!world.locked && world.vault.entries.isNotEmpty()) {
                        val id = world.vault.entries.keys.elementAt(world.random.nextInt(world.vault.entries.size))
                        val existing = world.editors.values.firstOrNull { it.id == id }
                        val slot = if (existing != null) (if (world.editors.containsKey(0) && world.editors[0]?.id == id) 1 else 0) else world.random.nextInt(2)
                        val window = if (existing != null) 1 - existing.window else world.random.nextInt(2)
                        world.open(slot, id, window, world.vault.entries[id]!!.kind)
                    }
                }
                world.check()
            } catch (error: Throwable) {
                return "step ${index + 1} (action ${action % 13}): ${error.message ?: error.javaClass.simpleName} | ${world.story.takeLast(12).joinToString(" | ")}"
            }
        }
        return null
    }

    private fun shrink(seed: Long, chain: List<Int>, runner: (Long, List<Int>) -> String?): List<Int> {
        var current = chain.toMutableList()
        var changed = true
        while (changed) {
            changed = false
            var index = current.size - 1
            while (index >= 0) {
                val trial = current.toMutableList().also { it.removeAt(index) }
                if (trial.isNotEmpty() && runner(seed, trial) != null) {
                    current = trial
                    changed = true
                }
                index--
            }
        }
        return current
    }

    private fun saveFailure(layer: String, seed: Long, seedChain: List<Int>, failure: String) {
        val home = System.getenv("HOME") ?: "."
        val file = File(System.getenv("SOAK_FAILURES") ?: "$home/.local/state/tessera-scenarios/android-failures.txt")
        file.parentFile?.mkdirs()
        file.appendText("layer=$layer seed=$seed failure=$failure chain=${seedChain.joinToString(",")}\n---\n")
    }

    @Test
    fun editorScenarioShort() {
        EditDrafts.clear("edit:entry-1")
        var chains = 0
        for (case in 0 until 40) {
            val seed = 0xA11CE000L + case
            val random = Random(seed)
            val chain = List(5 + random.nextInt(20)) { random.nextInt(13) * 97 + random.nextInt(31) }
            chains++
            val failure = runEditorChain(seed, chain)
            if (failure != null) {
                val shrunk = shrink(seed, chain, ::runEditorChain)
                saveFailure("android-editor", seed, shrunk, failure)
                throw AssertionError("editor chain failed seed=$seed chain=$shrunk: $failure")
            }
        }
        assertTrue(chains == 40)
    }

    private data class LockModel(
        var unlocked: Boolean = false,
        var session: String? = null,
        var holds: Int = 0,
        var lastUsed: Long = 0,
        var sessionStarted: Long = 0,
        var sessionTouched: Long = 0,
        var choice: LockAfter = LockAfter.THREE_MINUTES,
    ) {
        fun minutes(): Int? = when (choice) {
            LockAfter.ONE_MINUTE -> 1
            LockAfter.THREE_MINUTES -> 3
            LockAfter.FIVE_MINUTES -> 5
            LockAfter.FIFTEEN_MINUTES -> 15
            LockAfter.ONE_HOUR -> 60
            else -> null
        }
    }

    private fun lockModelLock(model: LockModel) {
        model.unlocked = false
        model.session = null
        model.lastUsed = 0
        model.sessionStarted = 0
        model.sessionTouched = 0
    }

    private fun activeSession(model: LockModel, now: Long): Boolean = now - model.sessionTouched < 60_000 && now - model.sessionStarted < 300_000

    private fun lockModelEvent(model: LockModel, now: Long, left: Boolean = false, screenOff: Boolean = false, manual: Boolean = false, restart: Boolean = false, opened: Boolean = false) {
        if (!model.unlocked && model.session == null) return
        if (model.session != null) {
            if (manual || screenOff || restart || opened || !activeSession(model, now)) lockModelLock(model)
            return
        }
        val due = manual || restart || (left && model.choice == LockAfter.LEAVE) || (screenOff && model.choice == LockAfter.SCREEN_OFF) ||
            (model.minutes() != null && model.lastUsed > 0 && now - model.lastUsed >= model.minutes()!! * 60_000L)
        if (due) lockModelLock(model)
    }

    private fun runLockChain(seed: Long, actions: List<Int>): String? {
        val random = Random(seed)
        var now = 0L
        val model = LockModel()
        val lock = VaultLock { now }
        val story = mutableListOf<String>()
        val names = listOf("enter the vault", "start a fill session", "lock", "change the lock timer", "manual lock", "screen off", "leave the app", "restart", "open the vault screen", "hold", "release", "wait", "touch the fill session")
        fun check() {
            assertEquals("unlocked", model.unlocked, lock.unlocked)
            assertEquals("session", model.session, lock.session?.domain)
            assertEquals("ui", model.unlocked && model.session == null, lock.isUiUnlocked())
            assertEquals("in fill", model.session != null, lock.inFillSession())
            val target = Target("shop.test", null)
            val other = Target("bank.test", null)
            if (!model.unlocked && model.session == null) {
                assertFalse(lock.isUnlockedFor(target))
            } else if (model.session == target.domain) {
                assertTrue("same target allowed in session", lock.isUnlockedFor(target))
                assertFalse("another site must ask first", lock.isUnlockedFor(other))
                assertFalse("ui is not unlocked during fill", lock.isUiUnlocked())
            } else if (model.unlocked && model.session == null) {
                assertTrue(lock.isUnlockedFor(target))
                assertTrue(lock.isUiUnlocked())
            }
            assertEquals("deadline presence", model.session != null || (model.unlocked && model.minutes() != null && model.lastUsed > 0), lock.deadline(now) != null)
        }
        actions.forEachIndexed { index, action ->
            try {
                val stepKind = action % 13
                story.add("${names[stepKind]} at ${now}ms")
                when (stepKind) {
                    0 -> {
                        if (!model.unlocked && model.session == null) {
                            lock.enter(now)
                            model.unlocked = true
                            model.session = null
                            model.lastUsed = now
                        }
                    }
                    1 -> {
                        val target = Target(sites[random.nextInt(sites.size)], null)
                        lock.enterFill(target, now)
                        model.session = target.domain
                        model.sessionStarted = now
                        model.sessionTouched = now
                        model.lastUsed = now
                    }
                    2 -> {
                        lock.lock()
                        lockModelLock(model)
                    }
                    3 -> {
                        val choice = listOf(LockAfter.LEAVE, LockAfter.ONE_MINUTE, LockAfter.THREE_MINUTES, LockAfter.SCREEN_OFF, LockAfter.RESTART, LockAfter.FIFTEEN_MINUTES)[random.nextInt(6)]
                        lock.setLockAfter(choice, now)
                        model.choice = choice
                        if (model.holds == 0) lockModelEvent(model, now)
                    }
                    4 -> {
                        lock.event(manual = true, now = now)
                        lockModelEvent(model, now, manual = true)
                    }
                    5 -> {
                        lock.event(screenOff = true, now = now)
                        lockModelEvent(model, now, screenOff = true)
                    }
                    6 -> {
                        lock.event(left = true, now = now)
                        lockModelEvent(model, now, left = true)
                    }
                    7 -> {
                        lock.event(restart = true, now = now)
                        lockModelEvent(model, now, restart = true)
                    }
                    8 -> {
                        lock.event(opened = true, now = now)
                        lockModelEvent(model, now, opened = true)
                    }
                    9 -> {
                        lock.hold()
                        model.holds++
                    }
                    10 -> {
                        lock.release(now)
                        if (model.holds > 0) model.holds--
                        if (model.holds == 0) lockModelEvent(model, now)
                    }
                    11 -> {
                        val advance = 1_000L * (1 + random.nextInt(120))
                        now += advance
                        lock.checkLock(now)
                        if (model.holds == 0) lockModelEvent(model, now)
                    }
                    12 -> {
                        val target = if (random.nextBoolean()) Target(model.session ?: sites[random.nextInt(sites.size)], null) else null
                        lock.touchSession(target, now)
                        model.lastUsed = now
                        if (model.session != null && (target == null || target.domain == model.session)) {
                            model.sessionTouched = now
                            if (model.holds == 0) lockModelEvent(model, now)
                        }
                    }
                }
                check()
            } catch (error: Throwable) {
                return "step ${index + 1} (action ${action % 13}, now=$now): ${error.message ?: error.javaClass.simpleName} | ${story.takeLast(12).joinToString(" | ")}"
            }
        }
        return null
    }

    @Test
    fun lockAndFillScenarioShort() {
        var chains = 0
        for (case in 0 until 50) {
            val seed = 0x10CC0000L + case
            val random = Random(seed)
            val chain = List(5 + random.nextInt(30)) { random.nextInt(13) * 53 + random.nextInt(29) }
            chains++
            val failure = runLockChain(seed, chain)
            if (failure != null) {
                val shrunk = shrink(seed, chain, ::runLockChain)
                saveFailure("android-lock", seed, shrunk, failure)
                throw AssertionError("lock chain failed seed=$seed chain=$shrunk: $failure")
            }
        }
        assertTrue(chains == 50)
    }

    private data class SaveEntry(val id: String, val title: String, val username: String?, val url: String, val groupId: String?, val password: String, val trashed: Boolean = false)

    private inner class SaveWorld(seed: Long) {
        val random = Random(seed)
        val entries = mutableListOf<SaveEntry>()
        val groups = mutableListOf(GroupInfo("work", "Work", 0u), GroupInfo("home", "Home", 0u))
        var nextId = 1
        var lastGroup: String? = null
        var outcomes = mutableListOf<Pair<SavedOutcomes.Kind, String>>()

        fun asEntry(item: SaveEntry) = Entry(
            id = item.id,
            kind = Kind.LOGIN,
            title = item.title,
            username = item.username,
            urls = listOf(item.url),
            groupId = item.groupId,
            groupName = groups.firstOrNull { it.id == item.groupId }?.name,
            hasPassword = true,
            hasTotp = false,
            totpPeriod = null,
            attachments = 0u,
            modified = 0u,
            trashed = if (item.trashed) 1u else null,
            used = null,
            tags = emptyList(),
        )

        fun related(site: String) = entries.filter { !it.trashed && it.url.contains(site) }

        fun expectedDestination(site: String, login: String?, password: String, current: String?, signup: Boolean, changing: Boolean, asNew: Boolean): SaveDestination {
            val target = Target(site, null)
            val list = related(site)
            val name = login?.trim()?.takeIf { it.isNotEmpty() }
            val match = when {
                asNew -> null
                changing && current != null -> list.firstOrNull { it.password == current && (name == null || it.username.equals(name, true)) }
                    ?: list.firstOrNull { it.password == current }
                signup -> name?.let { n -> list.firstOrNull { it.username.equals(n, true) } }
                    ?: list.firstOrNull { it.username.isNullOrEmpty() && it.password == password }
                name != null -> list.firstOrNull { it.username.equals(name, true) }
                    ?: list.firstOrNull { it.username.isNullOrEmpty() && it.password == password }
                else -> list.firstOrNull { it.password == password } ?: list.singleOrNull()
            }
            if (match != null) return SaveDestination.Update(match.id, match.title, match.groupId)
            val group = list.firstNotNullOfOrNull { it.groupId?.takeIf { g -> groups.any { it.id == g } } }
                ?: lastGroup?.takeIf { g -> groups.any { it.id == g } }
            return SaveDestination.New(group)
        }

        fun expectedLocked(site: String, login: String?): SaveDestination {
            val list = related(site)
            val name = login?.trim()?.takeIf { it.isNotEmpty() }
            val found = name?.let { wanted -> list.firstOrNull { it.username.equals(wanted, ignoreCase = true) } }
            if (found != null) return SaveDestination.Update(found.id, found.title, found.groupId)
            val group = list.firstNotNullOfOrNull { it.groupId?.takeIf { g -> groups.any { it.id == g } } }
                ?: lastGroup?.takeIf { g -> groups.any { it.id == g } }
            return SaveDestination.New(group)
        }

        fun save(site: String, title: String, login: String?, password: String, current: String?, signup: Boolean, changing: Boolean, asNew: Boolean, locked: Boolean) {
            val name = login?.trim()?.takeIf { it.isNotEmpty() }
            val target = Target(site, null)
            val expected = if (locked) expectedLocked(site, login) else expectedDestination(site, name, password, current, signup, changing, asNew)
            val modelRelated = related(site)
            val matched = (expected as? SaveDestination.Update)?.id
            val match = if (locked) null else matched?.let { id -> modelRelated.first { it.id == id }.let { MatchResult(it.id, it.title, "matched", modelRelated.size) } }
            val actual = SaveDestinations.choose(match, entries.map { asEntry(it) }, groups, target, lastGroup, locked, login.orEmpty())
            assertEquals("save destination for $site/$login", expected, actual)
            assertTrue("chosen destination must stay valid", SaveDestinations.valid(actual, entries.map { asEntry(it) }, groups))
            when (expected) {
                is SaveDestination.Update -> {
                    val entry = entries.first { it.id == expected.id }
                    val passwordChanged = entry.password != password
                    val named = name != null && entry.username.isNullOrEmpty()
                    if (!passwordChanged && !named) {
                        outcomes.add(SavedOutcomes.Kind.AlreadyHasPassword to entry.title)
                    } else {
                        val index = entries.indexOf(entry)
                        entries[index] = entry.copy(password = if (passwordChanged) password else entry.password, username = if (named) name else entry.username)
                        outcomes.add((if (passwordChanged) SavedOutcomes.Kind.UpdatedPassword else SavedOutcomes.Kind.AddedLogin) to entry.title)
                    }
                }
                is SaveDestination.New -> {
                    val id = "save-${nextId++}"
                    entries.add(SaveEntry(id, title, name, "https://$site", expected.groupId, password))
                    outcomes.add(SavedOutcomes.Kind.Created to title)
                }
            }
        }

        fun check() {
            assertTrue("outcomes must report new or update but never lose action", outcomes.all { it.second.isNotEmpty() })
            entries.forEach { entry -> assertTrue(entry.title.isNotEmpty()) }
        }
    }

    private fun runSaveChain(seed: Long, actions: List<Int>): String? {
        val world = SaveWorld(seed)
        val story = mutableListOf<String>()
        val names = listOf("save", "change a password", "save while locked", "sign up", "save as a new login", "change the last group", "check the outcome")
        actions.forEachIndexed { index, action ->
            try {
                val site = sites[world.random.nextInt(sites.size)]
                val login = listOf("alice", "bob", "ALICE", "").let { it[world.random.nextInt(it.size)] }
                val password = listOf("pass-1", "pass-2", "secret-старый")[world.random.nextInt(3)]
                val current = world.entries.randomOrNull(world.random)?.password
                val mode = action % 7
                story.add("${names[mode]} on $site as ${login.ifEmpty { "(no login)" }}")
                when (mode) {
                    0 -> world.save(site, "Site", login, password, null, false, false, false, locked = false)
                    1 -> world.save(site, "Site", login, password, current, false, true, false, locked = false)
                    2 -> world.save(site, "Site", login, password, null, false, false, false, locked = true)
                    3 -> world.save(site, "Site", login, password, null, true, false, false, locked = false)
                    4 -> world.save(site, "Site", login, password, null, false, false, true, locked = false)
                    5 -> if (world.random.nextBoolean()) world.lastGroup = listOf(null, "work", "home", "gone")[world.random.nextInt(4)]
                    6 -> {
                        world.save(site, "Site", login, password, null, false, false, false, locked = world.random.nextInt(3) == 0)
                        val result = listOf(SaveResult.CREATED, SaveResult.UPDATED_PASSWORD, SaveResult.ADDED_LOGIN, SaveResult.ALREADY_HAS_PASSWORD)[world.random.nextInt(4)]
                        val kind = SavedOutcomes.kind(result)
                        assertEquals(result == SaveResult.CREATED, kind == SavedOutcomes.Kind.Created)
                        assertEquals(result == SaveResult.UPDATED_PASSWORD || result == SaveResult.ADDED_LOGIN, SavedOutcomes.updated(result))
                        world.outcomes.add(kind to "checked")
                    }
                }
                world.check()
            } catch (error: Throwable) {
                return "step ${index + 1} (action ${action % 7}): ${error.message ?: error.javaClass.simpleName} | ${story.takeLast(12).joinToString(" | ")}"
            }
        }
        return null
    }

    private fun <T> List<T>.randomOrNull(random: Random): T? = if (isEmpty()) null else this[random.nextInt(size)]

    @Test
    fun autofillSaveSheetScenarioShort() {
        for (case in 0 until 50) {
            val seed = 0x5A7E0000L + case
            val random = Random(seed)
            val chain = List(5 + random.nextInt(25)) { random.nextInt(7) * 41 + random.nextInt(23) }
            val failure = runSaveChain(seed, chain)
            if (failure != null) {
                val shrunk = shrink(seed, chain, ::runSaveChain)
                saveFailure("android-save", seed, shrunk, failure)
                throw AssertionError("save chain failed seed=$seed chain=$shrunk: $failure")
            }
        }
    }

    private fun runSavedChain(layer: String, seed: Long, chain: List<Int>): String? = when (layer) {
        "editor" -> runEditorChain(seed, chain)
        "lock" -> runLockChain(seed, chain)
        "save" -> runSaveChain(seed, chain)
        else -> throw VaultFailure("unknown saved chain layer $layer")
    }

    @Test
    fun controlSavedChains() {
        val file = File("src/test/resources/scenario-saved-chains.txt")
        if (!file.exists()) return
        file.readLines().forEachIndexed { index, raw ->
            val line = raw.trim()
            if (line.isEmpty() || line.startsWith("#")) return@forEachIndexed
            val parts = line.split(Regex("\\s+"))
            if (parts.size != 3) throw AssertionError("saved chain line ${index + 1} is malformed: $line")
            val chain = if (parts[2].isBlank()) emptyList() else parts[2].split(",").map { it.trim().toInt() }
            val failure = runSavedChain(parts[0], parts[1].toLong(), chain)
            if (failure != null) throw AssertionError("saved ${parts[0]} chain seed=${parts[1]} chain=$chain failed: $failure")
        }
    }

    @Test
    fun controlSoak() {
        val seconds = System.getProperty("tessera.soakSeconds")?.toLongOrNull() ?: System.getenv("SOAK_SECONDS")?.toLongOrNull() ?: 0L
        if (seconds <= 0L) return
        val deadline = System.getProperty("tessera.soakDeadline")?.toLongOrNull() ?: System.getenv("SOAK_DEADLINE")?.toLongOrNull()
        val started = System.currentTimeMillis()
        var seed = System.getProperty("tessera.soakStartSeed")?.toLongOrNull() ?: System.getenv("SOAK_START_SEED")?.toLongOrNull() ?: started
        var chains = 0L
        var steps = 0L
        var failures = 0L
        while (true) {
            val elapsed = (System.currentTimeMillis() - started) / 1000
            if (elapsed >= seconds) break
            if (deadline != null && System.currentTimeMillis() / 1000 >= deadline) break
            val random = Random(seed)
            val mode = (seed and 3L).toInt()
            val chainSize: Int
            when (mode) {
                0 -> {
                    val chain = List(5 + random.nextInt(35)) { random.nextInt(13) * 97 + random.nextInt(31) }
                    chainSize = chain.size
                    val failure = runEditorChain(seed, chain)
                    if (failure != null) {
                        failures++
                        val shrunk = shrink(seed, chain, ::runEditorChain)
                        saveFailure("android-editor", seed, shrunk, failure)
                        println("SOAK FAILURE editor seed=$seed chain=$shrunk: $failure")
                    }
                }
                1 -> {
                    val chain = List(5 + random.nextInt(35)) { random.nextInt(13) * 53 + random.nextInt(29) }
                    chainSize = chain.size
                    val failure = runLockChain(seed, chain)
                    if (failure != null) {
                        failures++
                        val shrunk = shrink(seed, chain, ::runLockChain)
                        saveFailure("android-lock", seed, shrunk, failure)
                        println("SOAK FAILURE lock seed=$seed chain=$shrunk: $failure")
                    }
                }
                else -> {
                    val chain = List(5 + random.nextInt(35)) { random.nextInt(7) * 41 + random.nextInt(23) }
                    chainSize = chain.size
                    val failure = runSaveChain(seed, chain)
                    if (failure != null) {
                        failures++
                        val shrunk = shrink(seed, chain, ::runSaveChain)
                        saveFailure("android-save", seed, shrunk, failure)
                        println("SOAK FAILURE save seed=$seed chain=$shrunk: $failure")
                    }
                }
            }
            chains++
            steps += chainSize
            if (chains % 100 == 0L) println("android soak: $chains chains, $steps actions, $failures failures, ${(System.currentTimeMillis() - started) / 1000}s")
            seed = seed * 6364136223846793005L + 1442695040888963407L
        }
        println("android soak finished: $chains chains, $steps actions, $failures failures, ${(System.currentTimeMillis() - started) / 1000}s")
    }
}
