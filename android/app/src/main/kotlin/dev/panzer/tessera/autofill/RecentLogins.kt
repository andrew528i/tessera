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
    fun fromApp(domain: String, now: Long = System.currentTimeMillis()): String? {
        logins.entries.removeAll { now - it.value.second !in 0 until KEEP_MILLIS }
        val packages = logins.keys.filter { it.startsWith("app:") }.map { it.removePrefix("app:") }
        val matched = Matcher.packagesFor(domain, packages)
        val names = matched.mapNotNull { logins["app:$it"]?.first?.username?.trim()?.takeIf(String::isNotEmpty) }.distinct()
        return names.singleOrNull()
    }

    @Synchronized
    fun forget(target: Target) {
        key(target)?.let(logins::remove)
    }
}

data class LoginGuess(val username: String?, val source: String)

object ConfirmedSaves {
    private const val KEEP_MILLIS = 3 * 60_000L
    private class Saved(val domain: String?, val packageName: String?, val username: String?, val password: String, val at: Long)
    private val saved = mutableListOf<Saved>()

    private fun name(username: String?) = username?.trim()?.takeIf(String::isNotEmpty)

    @Synchronized
    fun note(target: Target, username: String?, password: String, now: Long = System.currentTimeMillis()) {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        saved += Saved(target.domain, target.packageName, name(username), password, now)
    }

    @Synchronized
    fun confirmed(target: Target, username: String?, password: String, now: Long = System.currentTimeMillis()): Boolean {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        val wanted = name(username)
        return saved.any {
            it.domain == target.domain && it.packageName == target.packageName && it.password == password &&
                (wanted == null || it.username == null || it.username.equals(wanted, ignoreCase = true))
        }
    }

    @Synchronized
    fun anonymous(target: Target, password: String, now: Long = System.currentTimeMillis()): Boolean {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        return saved.any { it.domain == target.domain && it.packageName == target.packageName && it.password == password && it.username == null }
    }
}

fun Form.guessLogin(browser: Boolean): LoginGuess {
    val typed = username?.trim()?.takeIf(String::isNotEmpty)
    if (typed != null) return LoginGuess(typed, "field")
    val earlier = RecentLogins.recall(target)?.username?.trim()?.takeIf(String::isNotEmpty)
    if (earlier != null) return LoginGuess(earlier, "earlier")
    val opener = target.domain?.takeIf { browser }?.let { RecentLogins.fromApp(it) }
    if (opener != null) return LoginGuess(opener, "app")
    return LoginGuess(null, "none")
}
