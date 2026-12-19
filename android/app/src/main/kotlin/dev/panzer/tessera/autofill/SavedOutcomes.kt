package dev.panzer.tessera.autofill

import android.content.Context
import dev.panzer.tessera.R
import uniffi.tessera.InboxResult
import uniffi.tessera.SaveResult

object SavedOutcomes {
    enum class Kind { Created, UpdatedPassword, AddedLogin, AlreadyHasPassword }

    fun kind(result: SaveResult?): Kind = when (result) {
        SaveResult.UPDATED_PASSWORD -> Kind.UpdatedPassword
        SaveResult.ADDED_LOGIN -> Kind.AddedLogin
        SaveResult.ALREADY_HAS_PASSWORD -> Kind.AlreadyHasPassword
        else -> Kind.Created
    }

    fun updated(result: SaveResult?): Boolean = result == SaveResult.UPDATED_PASSWORD || result == SaveResult.ADDED_LOGIN

    fun title(context: Context, result: SaveResult?, title: String): String = when (result) {
        SaveResult.UPDATED_PASSWORD -> context.getString(R.string.autofill_updated_title)
        SaveResult.ADDED_LOGIN -> context.getString(R.string.autofill_login_updated_title)
        SaveResult.ALREADY_HAS_PASSWORD -> context.getString(R.string.autofill_already_has_password, title)
        else -> context.getString(R.string.autofill_saved_title)
    }

    fun subtitle(context: Context, title: String, username: String?): String =
        if (username.isNullOrEmpty()) title else context.getString(R.string.autofill_outcome_pair, title, username)

    fun history(context: Context): String = context.getString(R.string.autofill_history_hint)

    fun lockedMessage(context: Context, result: InboxResult): String {
        val title = result.title.orEmpty()
        if (result.result == SaveResult.ALREADY_HAS_PASSWORD) return context.getString(R.string.autofill_already_has_password, title)
        val head = title(context, result.result, title)
        val line = subtitle(context, title, result.username)
        val tail = if (result.result == SaveResult.UPDATED_PASSWORD) " · " + history(context) else ""
        return "$head · $line$tail"
    }
}
