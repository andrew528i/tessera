package dev.panzer.tessera.ui.screens

import dev.panzer.tessera.ui.CUSTOM
import dev.panzer.tessera.ui.MARKDOWN_DETECTED
import dev.panzer.tessera.ui.MARKDOWN_OFF
import dev.panzer.tessera.ui.MARKDOWN_ON
import dev.panzer.tessera.ui.MARKDOWN_OPTION
import dev.panzer.tessera.ui.NOTES
import dev.panzer.tessera.ui.PASSKEY
import dev.panzer.tessera.ui.PASSKEY_NAME
import dev.panzer.tessera.ui.PASSKEY_RP
import dev.panzer.tessera.ui.TITLE
import dev.panzer.tessera.ui.kindFields
import uniffi.tessera.FieldValue
import uniffi.tessera.ItemDetails
import uniffi.tessera.Kind
import uniffi.tessera.typedValue

internal object EditRules {
    fun fromItem(item: ItemDetails): EditDraft {
        val freshValues = mutableMapOf<String, String>()
        val freshOriginal = mutableMapOf<String, String>()
        val freshCustom = mutableListOf<CustomField>()
        var freshTitle = ""
        item.fields.forEach { field ->
            when {
                field.name.startsWith(PASSKEY) -> return@forEach
                field.name == TITLE -> {
                    freshTitle = field.value
                    freshOriginal[TITLE] = field.value
                }
                kindFields.getValue(item.entry.kind).any { it.name == field.name } -> {
                    val typed = typedValue(field.name, field.value) ?: field.value
                    freshValues[field.name] = typed
                    freshOriginal[field.name] = typed
                }
                else -> {
                    freshCustom += CustomField(field.name.removePrefix(CUSTOM), field.value, field.protected)
                    freshOriginal[field.name] = field.value
                }
            }
        }
        val named = item.fields.associate { it.name to it.value }
        val freshPasskey = item.entry.passkeys.ifEmpty { listOfNotNull(item.entry.passkey) }
            .map { listOfNotNull(it.label.trim().ifEmpty { null }, it.rp, it.userName.ifEmpty { null }).joinToString("  ·  ") }
            .ifEmpty { listOfNotNull(named[PASSKEY_RP]?.takeIf { it.isNotEmpty() }?.let { rp -> listOfNotNull(rp, named[PASSKEY_NAME]?.ifEmpty { null }).joinToString("  ·  ") }) }
            .joinToString("\n")
            .ifEmpty { null }
        val originalCustom = freshOriginal.keys.filter { name ->
            name != TITLE && !name.startsWith(PASSKEY) && kindFields.getValue(item.entry.kind).none { it.name == name }
        }
        val markdown = item.options.firstOrNull { it.name == MARKDOWN_OPTION }?.value?.takeIf { it == MARKDOWN_ON || it == MARKDOWN_OFF || it == MARKDOWN_DETECTED }
        return EditDraft(
            title = freshTitle,
            values = freshValues,
            baseline = freshOriginal,
            original = freshOriginal,
            custom = freshCustom,
            originalFields = freshCustom,
            originalCustom = originalCustom,
            passkeyFields = item.fields.map { it.name }.filter { it.startsWith(PASSKEY) },
            passkey = freshPasskey,
            dropPasskey = false,
            group = item.entry.groupId,
            originalGroup = item.entry.groupId,
            kind = item.entry.kind,
            tags = item.entry.tags,
            revision = item.revision,
            loaded = true,
            markdown = null,
            originalMarkdown = markdown,
            markdownResolved = item.markdown && item.entry.kind == Kind.NOTE,
            notesProtected = item.fields.firstOrNull { it.name == NOTES }?.protected == true,
        )
    }

    fun apply(current: EditDraft?, item: ItemDetails, merge: Boolean): EditDraft {
        if (merge && current != null && item.revision != current.revision) return current
        val fresh = fromItem(item)
        if (!merge || current == null) return fresh
        val values = fresh.values.toMutableMap()
        val custom = fresh.custom.toMutableList()
        var title = fresh.title
        var group = fresh.group
        var dropPasskey = fresh.dropPasskey
        var markdown = fresh.markdown
        if (current.title.trim() != current.baseline[TITLE].orEmpty().trim()) title = current.title
        kindFields.getValue(fresh.kind).forEach { spec ->
            val name = spec.name
            if (current.values[name].orEmpty().trim() != current.baseline[name].orEmpty().trim()) {
                values[name] = current.values[name].orEmpty()
            }
        }
        if (current.custom != current.originalFields) {
            custom.clear()
            custom.addAll(current.custom)
        }
        if (current.group != current.originalGroup) group = current.group
        if (current.markdown != null) markdown = current.markdown
        dropPasskey = current.dropPasskey
        return fresh.copy(
            title = title,
            values = values,
            custom = custom,
            group = group,
            dropPasskey = dropPasskey,
            markdown = markdown,
        )
    }

    fun markdownBase(original: String?, resolved: Boolean, detected: Boolean, notesChanged: Boolean): Boolean = when (original) {
        MARKDOWN_ON -> true
        MARKDOWN_OFF -> false
        else -> if (notesChanged) detected else resolved
    }

    fun markdownOn(original: String?, override: String?, resolved: Boolean, detected: Boolean, notesChanged: Boolean): Boolean = when (override) {
        MARKDOWN_ON -> true
        MARKDOWN_OFF -> false
        else -> markdownBase(original, resolved, detected, notesChanged)
    }

    fun markdownDetected(original: String?, override: String?, resolved: Boolean, detected: Boolean, notesChanged: Boolean): Boolean =
        override == null && original != MARKDOWN_ON && original != MARKDOWN_OFF && markdownBase(original, resolved, detected, notesChanged)

    fun dirty(draft: EditDraft, pendingGroup: Boolean = false): Boolean = draft.title.trim() != draft.baseline[TITLE].orEmpty() ||
        kindFields.getValue(draft.kind).any { draft.values[it.name].orEmpty().trim() != draft.baseline[it.name].orEmpty().trim() } ||
        draft.custom.toList() != draft.originalFields.toList() ||
        draft.group != draft.originalGroup ||
        pendingGroup ||
        draft.dropPasskey ||
        draft.markdown != null

    fun empty(draft: EditDraft): Boolean = draft.title.isBlank() &&
        kindFields.getValue(draft.kind).all { draft.values[it.name].isNullOrBlank() } &&
        draft.custom.all { it.value.isBlank() }

    fun changes(draft: EditDraft, id: String?, fallbackTitle: String): List<FieldValue> = buildList {
        val finalTitle = draft.title.trim().ifEmpty { fallbackTitle }
        if (id == null || finalTitle != draft.baseline[TITLE].orEmpty().trim()) {
            add(FieldValue(TITLE, finalTitle, false))
        }
        val specs = kindFields.getValue(draft.kind)
        specs.forEach { spec ->
            val now = when {
                spec.multiline -> draft.values[spec.name].orEmpty().trimEnd()
                else -> draft.values[spec.name].orEmpty().trim()
            }
            val was = when {
                spec.multiline -> draft.baseline[spec.name].orEmpty().trimEnd()
                else -> draft.baseline[spec.name].orEmpty().trim()
            }
            if (id == null) {
                if (now.isNotEmpty() || draft.original.containsKey(spec.name)) add(FieldValue(spec.name, now.ifEmpty { null }, spec.secret || (spec.name == NOTES && draft.notesProtected)))
            } else if (now != was) {
                add(FieldValue(spec.name, now.ifEmpty { null }, spec.secret || (spec.name == NOTES && draft.notesProtected)))
            }
        }
        val kept = draft.custom.filter { it.name.isNotBlank() }.map { CUSTOM + it.name.trim() }.toSet()
        draft.custom.filter { it.name.isNotBlank() }.forEach { field ->
            val key = CUSTOM + field.name.trim()
            val old = draft.originalFields.firstOrNull { it.name == field.name.trim() }
            if (id == null || old == null || old.value != field.value || old.protected != field.protected) {
                add(FieldValue(key, field.value.ifEmpty { null }, field.protected))
            }
        }
        draft.originalCustom.filter { id != null && it !in kept }.forEach { add(FieldValue(it, null, false)) }
        if (draft.dropPasskey) draft.passkeyFields.forEach { add(FieldValue(it, null, false)) }
        if (draft.kind == Kind.NOTE && draft.markdown != null && draft.markdown != draft.originalMarkdown) {
            add(FieldValue(MARKDOWN_OPTION, draft.markdown, false))
        }
    }
}
