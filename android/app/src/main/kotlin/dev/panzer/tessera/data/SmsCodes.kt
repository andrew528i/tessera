package dev.panzer.tessera.data

data class SmsCode(val code: String, val sender: String, val received: Long)

object SmsCodes {
    const val LIFETIME_MILLIS = 5 * 60_000L
    private const val KEEP = 3
    private const val NEAR = 48
    private val codes = ArrayDeque<SmsCode>()
    private val used = mutableMapOf<String, Long>()

    private val keyword = Regex(
        """код|парол|подтвер|одноразов|смс|вход|code|passcode|password|otp|verif|confirm|authenticat|login|log in|sign.?in|\bpin\b|\bsms\b""",
        RegexOption.IGNORE_CASE,
    )
    private val mixed = Regex("""(?<![\p{L}\d])(?=[A-Z\d]*\d)(?=[A-Z\d]*[A-Z])[A-Z\d]{4,8}(?![\p{L}\d])""")
    private val phone = Regex("""(?<!\d)(\+\d[\d ()-]{9,}\d|8[ (]?\d{3}[) ]?\d{3}[ -]?\d{2}[ -]?\d{2})(?!\d)""")
    private const val MIXED_NEAR = 16
    private val candidate = Regex("""(?<![\p{L}\d*•#+@])(\d{3}[ -]\d{3}|\d{4,8})(?!\d)""")
    private val money = Regex("""^\s?(₽|руб|rub|usd|eur|\$|€|%|р\.|р(?!\p{L}))""", RegexOption.IGNORE_CASE)
    private val moneyBefore = Regex("""(₽|\$|€|руб\.?|rub|usd|eur)\s?$""", RegexOption.IGNORE_CASE)

    @Synchronized
    fun remember(code: SmsCode) {
        codes.removeAll { it.code == code.code && it.sender.equals(code.sender, ignoreCase = true) }
        codes.addFirst(code)
        while (codes.size > KEEP) codes.removeLast()
    }

    @Synchronized
    fun fresh(now: Long = System.currentTimeMillis()): List<SmsCode> {
        codes.removeAll { now - it.received !in 0 until LIFETIME_MILLIS }
        return codes.toList()
    }

    fun latest(now: Long = System.currentTimeMillis(), length: Int? = null): SmsCode? {
        val unused = fresh(now).filter { it.code !in usedCodes(now) }
        return unused.firstOrNull { length == null || it.code.length == length } ?: unused.firstOrNull()
    }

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

    fun extract(body: String): String? {
        val keywords = keyword.findAll(body).map { it.range }.toList()
        if (keywords.isEmpty()) return null
        val phones = phone.findAll(body).map { it.range }.toList()
        val digits = candidate.findAll(body)
            .filterNot { match -> phones.any { match.range.first in it } }
            .filterNot { match -> partOfNumber(body, match.range) || money.containsMatchIn(body.substring(match.range.last + 1)) || moneyBefore.containsMatchIn(body.substring(0, match.range.first)) }
            .map { match -> match to keywords.minOf { distance(it, match.range) } }
            .filter { (_, distance) -> distance <= NEAR }
            .minByOrNull { (_, distance) -> distance }
        if (digits != null) return digits.first.value.filter(Char::isDigit)
        return mixed.findAll(body)
            .filter { match -> keywords.any { match.range.first > it.last && match.range.first - it.last <= MIXED_NEAR } }
            .firstOrNull()?.value
    }

    private fun partOfNumber(body: String, range: IntRange): Boolean {
        val before = body.getOrNull(range.first - 1)
        val beforeThat = body.getOrNull(range.first - 2)
        val after = body.getOrNull(range.last + 1)
        val afterThat = body.getOrNull(range.last + 2)
        val joined = setOf('.', ',', ':', '/', '-')
        return (before in joined && beforeThat?.isDigit() == true) || (after in joined && afterThat?.isDigit() == true)
    }

    private fun distance(keyword: IntRange, code: IntRange): Int = when {
        code.first > keyword.last -> code.first - keyword.last
        keyword.first > code.last -> keyword.first - code.last
        else -> 0
    }
}
