package dev.panzer.tessera.autofill

object RecentLogins {
    private const val KEEP_MILLIS = 15 * 60_000L
    private val logins = mutableMapOf<String, Pair<String, Long>>()

    private fun key(target: Target): String? = target.domain?.let { "web:" + Matcher.base(it.removePrefix("www.")) } ?: target.packageName?.let { "app:$it" }

    @Synchronized
    fun remember(target: Target, username: String, now: Long = System.currentTimeMillis()) {
        val name = username.trim().takeIf { it.isNotEmpty() } ?: return
        key(target)?.let { logins[it] = name to now }
    }

    @Synchronized
    fun recall(target: Target, now: Long = System.currentTimeMillis()): String? {
        logins.entries.removeAll { now - it.value.second !in 0 until KEEP_MILLIS }
        return key(target)?.let { logins[it]?.first }
    }

    @Synchronized
    fun forget(target: Target) {
        key(target)?.let(logins::remove)
    }
}
