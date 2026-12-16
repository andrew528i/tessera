package dev.panzer.tessera

import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.tessera.Entry
import uniffi.tessera.Kind

class MatcherTest {
    private fun login(title: String, vararg urls: String, kind: Kind = Kind.LOGIN, trashed: ULong? = null) = Entry(
        id = title, kind = kind, title = title, username = "me", urls = urls.toList(), groupId = null, groupName = null,
        hasPassword = true, hasTotp = false, totpPeriod = null, attachments = 0u, modified = 0u, trashed = trashed, used = null, tags = emptyList(),
    )

    private val entries = listOf(
        login("GitHub", "https://github.com"),
        login("GitHub Enterprise", "https://git.corp.example.com"),
        login("Gov", "https://www.gosuslugi.ru"),
        login("BBC", "https://account.bbc.co.uk/signin"),
        login("Slack", "androidapp://com.Slack"),
        login("Bank", "https://online.bank.example"),
        login("Note", "https://github.com", kind = Kind.NOTE),
        login("Old", "https://github.com", trashed = 1u),
    )

    @Test
    fun exactHostsBeatSameSiteSubdomains() {
        assertEquals(listOf("GitHub"), Matcher.rank(entries, Target("github.com", null)).map { it.title })
        assertEquals(listOf("GitHub"), Matcher.rank(entries, Target("gist.github.com", null)).map { it.title })
        assertEquals(listOf("Gov"), Matcher.rank(entries, Target("esia.gosuslugi.ru", null)).map { it.title })
        assertEquals(listOf("BBC"), Matcher.rank(entries, Target("www.bbc.co.uk", null)).map { it.title })
        assertEquals(emptyList<String>(), Matcher.rank(entries, Target("evil-github.com", null)).map { it.title })
        assertEquals(emptyList<String>(), Matcher.rank(entries, Target("co.uk", null)).map { it.title })
    }

    @Test
    fun onlyTheSameSiteOrAppCountsAsTheSameLogin() {
        val mail = login("Mail", "https://mail.ru")
        assertEquals(true, Matcher.sameSite(mail, Target("e.mail.ru", null)))
        assertEquals(false, Matcher.sameSite(mail, Target("mail.com", null)))
        assertEquals(true, Matcher.sameSite(entries.first { it.title == "Slack" }, Target(null, "com.slack")))
        assertEquals(false, Matcher.sameSite(login("Panzer", "https://elsewhere.example"), Target(null, "dev.panzer.app")))
    }

    @Test
    fun theLoginUsedLastComesFirstAmongEqualMatches() {
        val work = login("Work GitHub", "https://github.com").copy(used = 5u)
        assertEquals(listOf("Work GitHub", "GitHub"), Matcher.rank(entries + work, Target("github.com", null)).map { it.title })
        val created = login("A new GitHub", "https://github.com").copy(modified = System.currentTimeMillis().toULong())
        assertEquals("a login that was only just created does not push out the one in use", listOf("Work GitHub", "A new GitHub", "GitHub"), Matcher.rank(entries + work + created, Target("github.com", null)).map { it.title })
    }

    @Test
    fun appsMatchByLinkHostOrTitle() {
        assertEquals(listOf("Slack"), Matcher.rank(entries, Target(null, "com.slack")).map { it.title })
        assertEquals(listOf("GitHub"), Matcher.rank(entries, Target(null, "com.github.android")).map { it.title })
        assertEquals(listOf("Bank"), Matcher.rank(entries, Target(null, "ru.bank.mobile")).map { it.title })
        assertEquals(emptyList<String>(), Matcher.rank(entries, Target(null, "com.android.chrome")).map { it.title })
    }

    @Test
    fun anAppWebViewStillMatchesThePageDomain() {
        val google = login("Google", "https://accounts.google.com")
        val linked = login("Linked", "androidapp://com.factorialhr.factorialapp")
        val vault = entries + google + linked
        val target = Target("accounts.google.com", "com.factorialhr.factorialapp", viaApp = true)
        assertEquals(listOf("Linked", "Google"), Matcher.rank(vault, target).map { it.title })
        assertEquals(emptyList<String>(), Matcher.rank(entries + google, Target("elsewhere.example", "com.factorialhr.factorialapp", viaApp = true)).map { it.title })
    }

    @Test
    fun newLoginsGetANameAndAddress() {
        assertEquals("Github", Matcher.title(Target("www.github.com", null)))
        assertEquals("https://github.com", Matcher.url(Target("www.github.com", null)))
        assertEquals("Telegram", Matcher.title(Target(null, "org.telegram.messenger")))
        assertEquals("androidapp://org.telegram.messenger", Matcher.url(Target(null, "org.telegram.messenger")))
    }

    @Test
    fun aLoginPickedByHandComesFirstOnTheNextStepOfTheSameSignIn() {
        val slack = Target(null, "com.Slack")
        val google = login("Google", "https://accounts.google.com").copy(username = "alex@gmail.com")
        val workSlack = login("Slack", "androidapp://com.Slack").copy(username = "alex@work.example.com")
        val vault = entries + listOf(google, workSlack)
        val now = 1_800_000_000_000L
        RecentLogins.forget(slack)
        RecentLogins.remember(slack, "alex@gmail.com", google.id, now)
        RecentLogins.remember(slack, "alex@gmail.com", now = now + 5_000)
        val recent = RecentLogins.recall(slack, now + 10_000)
        assertEquals("typing the same email again keeps the picked login", google.id, recent?.entryId)
        assertEquals(listOf("Google", "Slack"), Matcher.offered(vault, slack, false, null, recent, null).map { it.title })
        assertEquals("a login the app knows still comes without a pick", listOf("Slack"), Matcher.offered(vault, slack, false, null, null, null).map { it.title })
        RecentLogins.remember(slack, "someone@else.example", now = now + 20_000)
        assertEquals("another email drops the picked login", null, RecentLogins.recall(slack, now + 30_000)?.entryId)
        assertEquals(null, RecentLogins.recall(slack, now + 20 * 60_000L))
        RecentLogins.forget(slack)
    }
}
