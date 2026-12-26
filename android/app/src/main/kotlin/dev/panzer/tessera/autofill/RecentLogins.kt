package dev.panzer.tessera.autofill

object PendingGenerated {
    private const val KEEP_MILLIS = 10 * 60_000L
    class Pending(
        val form: Form,
        val username: String?,
        val password: String,
        val savedInInbox: Boolean,
        val changing: Boolean,
        val signup: Boolean,
        val at: Long,
        val entry: String? = null,
    )

    private val pending = mutableMapOf<String, Pending>()

    private fun key(target: Target): String? =
        target.domain?.let { "web:" + Matcher.base(it.removePrefix("www.")) } ?: target.packageName?.let { "app:$it" }

    @Synchronized
    fun note(
        target: Target,
        form: Form,
        username: String?,
        password: String,
        savedInInbox: Boolean = false,
        changing: Boolean = form.changing,
        signup: Boolean = form.signup,
        now: Long = System.currentTimeMillis(),
        entry: String? = null,
    ) {
        pending.entries.removeAll { now - it.value.at !in 0 until KEEP_MILLIS }
        val key = key(target) ?: return
        pending[key] = Pending(form, username?.trim()?.takeIf { it.isNotEmpty() }, password, savedInInbox, changing, signup, now, entry)
    }

    @Synchronized
    fun saved(target: Target, now: Long = System.currentTimeMillis()): Pending? {
        pending.entries.removeAll { now - it.value.at !in 0 until KEEP_MILLIS }
        return key(target)?.let { pending[it] }?.takeIf { it.entry != null }
    }

    @Synchronized
    fun take(target: Target, now: Long = System.currentTimeMillis()): Pending? {
        pending.entries.removeAll { now - it.value.at !in 0 until KEEP_MILLIS }
        return key(target)?.let { pending.remove(it) }
    }

    @Synchronized
    fun clear(target: Target) {
        key(target)?.let(pending::remove)
    }

    @Synchronized
    fun clearAll() {
        pending.clear()
    }
}

object BrowserDomains {
    private const val KEEP_MILLIS = 15 * 60_000L
    private val domains = mutableMapOf<String, Pair<String, Long>>()

    @Synchronized
    fun remember(packageName: String?, domain: String?, now: Long = System.currentTimeMillis()) {
        val key = packageName?.trim()?.takeIf { it.isNotEmpty() } ?: return
        val host = domain?.trim()?.takeIf { it.isNotEmpty() } ?: return
        domains[key] = host to now
    }

    @Synchronized
    fun recent(packageName: String?, now: Long = System.currentTimeMillis()): String? {
        domains.entries.removeAll { now - it.value.second !in 0 until KEEP_MILLIS }
        val key = packageName?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        return domains[key]?.first
    }

    @Synchronized
    fun clear() {
        domains.clear()
    }
}

fun looksLikeOneTimeCode(value: String): Boolean =
    value.length in 4..8 && value.all(Char::isDigit)

object RecentLogins {
    private const val KEEP_MILLIS = 15 * 60_000L
    private val logins = mutableMapOf<String, Pair<Recent, Long>>()

    data class Recent(val username: String?, val entryId: String?)

    private fun key(target: Target): String? = target.domain?.let { "web:" + Matcher.base(it.removePrefix("www.")) } ?: target.packageName?.let { "app:$it" }

    @Synchronized
    fun remember(target: Target, username: String?, entryId: String? = null, now: Long = System.currentTimeMillis()) {
        val key = key(target) ?: return
        val name = username?.trim()?.takeIf { it.isNotEmpty() }
        if (name != null && entryId == null && looksLikeOneTimeCode(name)) return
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

    @Synchronized
    fun clear() {
        logins.clear()
    }
}

object RecentCards {
    private const val KEEP_MILLIS = 5 * 60_000L
    private val cards = mutableMapOf<String, Pair<String, Long>>()

    private fun key(target: Target): String? = target.domain?.let { "web:" + Matcher.base(it.removePrefix("www.")) } ?: target.packageName?.let { "app:$it" }

    @Synchronized
    fun remember(target: Target, entryId: String, now: Long = System.currentTimeMillis()) {
        val key = key(target) ?: return
        cards[key] = entryId to now
    }

    @Synchronized
    fun recall(target: Target, now: Long = System.currentTimeMillis()): String? {
        cards.entries.removeAll { now - it.value.second !in 0 until KEEP_MILLIS }
        return key(target)?.let { cards[it]?.first }
    }

    @Synchronized
    fun clear() {
        cards.clear()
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

    private fun same(left: String?, right: String?): Boolean {
        if (left == null || right == null) return left == right
        val a = left.lowercase().removePrefix("www.")
        val b = right.lowercase().removePrefix("www.")
        return a == b || Matcher.base(a) == Matcher.base(b)
    }

    private fun sameTarget(item: Saved, target: Target): Boolean =
        same(item.domain, target.domain) && item.packageName == target.packageName

    @Synchronized
    fun any(target: Target, password: String, now: Long = System.currentTimeMillis()): Boolean {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        return saved.any { sameTarget(it, target) && it.password == password }
    }

    @Synchronized
    fun confirmed(target: Target, username: String?, password: String, now: Long = System.currentTimeMillis()): Boolean {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        val wanted = name(username)
        return saved.any {
            sameTarget(it, target) && it.password == password &&
                (wanted == null || it.username == null || it.username.equals(wanted, ignoreCase = true))
        }
    }

    @Synchronized
    fun anonymous(target: Target, password: String, now: Long = System.currentTimeMillis()): Boolean {
        saved.removeAll { now - it.at > KEEP_MILLIS }
        return saved.any { sameTarget(it, target) && it.password == password && it.username == null }
    }

    @Synchronized
    fun clear() {
        saved.clear()
    }
}

fun Form.guessLogin(browser: Boolean): LoginGuess {
    val typed = username?.trim()?.takeIf(String::isNotEmpty)
    if (typed != null) return LoginGuess(typed, "field")
    val recalled = RecentLogins.recall(target)
    val earlier = recalled?.username?.trim()?.takeIf(String::isNotEmpty)?.takeIf { recalled.entryId != null || steps > 0 }
    if (earlier != null) return LoginGuess(earlier, "earlier")
    val opener = target.domain?.takeIf { browser }?.let { RecentLogins.fromApp(it) }
    if (opener != null) return LoginGuess(opener, "app")
    return LoginGuess(null, "none")
}
