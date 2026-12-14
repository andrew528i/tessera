package dev.panzer.tessera.autofill

object RecentLogins {
    private const val KEEP_MILLIS = 15 * 60_000L
    private val logins = mutableMapOf<String, Pair<Recent, Long>>()

    data class Recent(val username: String?, val entryId: String?)

    private fun key(target: Target): String? = target.domain?.let { "web:" + Matcher.base(it.removePrefix("www.")) } ?: target.packageName?.let { "app:$it" }

    @Synchronized
    fun remember(target: Target, username: String?, entryId: String? = null, now: Long = System.currentTimeMillis()) {
        val key = key(target) ?: return
        val name = username?.trim()?.takeIf { it.isNotEmpty() }
        val known = logins[key]?.takeIf { now - it.second in 0 until KEEP_MILLIS }?.first
        val entry = entryId ?: known?.entryId?.takeIf { name == null || known.username.equals(name, ignoreCase = true) }
        if (name == null && entry == null) return
        logins[key] = Recent(name ?: known?.username, entry) to now
    }

    @Synchronized
    fun recall(target: Target, now: Long = System.currentTimeMillis()): Recent? {
        logins.entries.removeAll { now - it.value.second !in 0 until KEEP_MILLIS }
        return key(target)?.let { logins[it]?.first }
    }

    @Synchronized
    fun forget(target: Target) {
        key(target)?.let(logins::remove)
    }
}
