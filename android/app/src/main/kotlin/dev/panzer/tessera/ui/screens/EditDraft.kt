package dev.panzer.tessera.ui.screens

import uniffi.tessera.Kind
import uniffi.tessera.Tag

internal data class CustomField(val name: String, val value: String, val protected: Boolean)

internal data class EditDraft(
    val title: String,
    val values: Map<String, String>,
    val baseline: Map<String, String>,
    val original: Map<String, String>,
    val custom: List<CustomField>,
    val originalFields: List<CustomField>,
    val originalCustom: List<String>,
    val passkeyFields: List<String>,
    val passkey: String?,
    val dropPasskey: Boolean,
    val group: String?,
    val originalGroup: String?,
    val kind: Kind,
    val tags: List<Tag>,
    val revision: String,
    val loaded: Boolean,
    val markdown: String? = null,
    val originalMarkdown: String? = null,
    val markdownResolved: Boolean = false,
    val notesProtected: Boolean = false,
)
internal object EditDrafts {
    private val drafts = mutableMapOf<String, EditDraft>()

    fun get(key: String): EditDraft? = drafts[key]

    fun save(key: String, draft: EditDraft) {
        drafts[key] = draft
    }

    fun clear(key: String) {
        drafts.remove(key)
    }
}
