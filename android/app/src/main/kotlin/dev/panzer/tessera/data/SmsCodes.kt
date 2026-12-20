package dev.panzer.tessera.data

import uniffi.tessera.parseSmsCode

data class SmsCode(val code: String, val sender: String, val received: Long, val app: String? = null)

object SmsCodes {
    const val LIFETIME_MILLIS = 5 * 60_000L
    private const val KEEP = 3
    private val codes = ArrayDeque<SmsCode>()
    private val used = mutableMapOf<String, Long>()

    @Synchronized
    fun remember(code: SmsCode) {
        used.remove(code.code)
        codes.removeAll { it.code == code.code && it.sender.equals(code.sender, ignoreCase = true) && it.app == code.app }
        codes.addFirst(code)
        while (codes.size > KEEP) codes.removeLast()
    }

    @Synchronized
    fun fresh(now: Long = System.currentTimeMillis()): List<SmsCode> {
        codes.removeAll { now - it.received !in 0 until LIFETIME_MILLIS }
        return codes.toList()
    }

    fun offered(now: Long = System.currentTimeMillis(), length: Int? = null): List<SmsCode> {
        val unused = fresh(now).filter { it.code !in usedCodes(now) }
        return if (length == null) unused else unused.filter { it.code.length == length }
    }

    fun latest(now: Long = System.currentTimeMillis(), length: Int? = null): SmsCode? =
        offered(now, length).firstOrNull()

    @Synchronized
    fun markUsed(code: String, now: Long = System.currentTimeMillis()) {
        used[code] = now
    }

    @Synchronized
    fun isRecent(code: String, now: Long = System.currentTimeMillis()): Boolean =
        code in usedCodes(now) || fresh(now).any { it.code == code }

    @Synchronized
    private fun usedCodes(now: Long): Set<String> {
        used.entries.removeAll { now - it.value !in 0 until LIFETIME_MILLIS }
        return used.keys.toSet()
    }

    fun extract(body: String): String? = parseSmsCode(body)
}
