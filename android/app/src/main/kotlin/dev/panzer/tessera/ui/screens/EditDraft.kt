package dev.panzer.tessera.ui.screens

import dev.panzer.tessera.data.ORDINARY_SPACE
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
    private data class Place(val key: String, val space: String)

    private val drafts = mutableMapOf<Place, EditDraft>()

    fun get(key: String, space: String = ORDINARY_SPACE): EditDraft? = drafts[Place(key, space)]

    fun save(key: String, draft: EditDraft, space: String = ORDINARY_SPACE) {
        drafts[Place(key, space)] = draft
    }

    fun clear(key: String, space: String = ORDINARY_SPACE) {
        drafts.remove(Place(key, space))
    }

    fun clear() = drafts.clear()
}
