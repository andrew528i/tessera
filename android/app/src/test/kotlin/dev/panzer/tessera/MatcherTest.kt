package dev.panzer.tessera

import dev.panzer.tessera.autofill.BrowserDomains
import dev.panzer.tessera.autofill.Matcher
import dev.panzer.tessera.autofill.RecentLogins
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.autofill.looksLikeOneTimeCode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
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
    fun aVerificationCodeIsNotKeptAsAnEarlierLogin() {
        val target = Target("shop.example.com", null)
        RecentLogins.forget(target)
        RecentLogins.remember(target, "tigardrew+shop@gmail.com")
        RecentLogins.remember(target, "6331")
        assertEquals("tigardrew+shop@gmail.com", RecentLogins.recall(target)?.username)
        assertTrue(looksLikeOneTimeCode("6331"))
        assertTrue(looksLikeOneTimeCode("7358"))
        assertFalse(looksLikeOneTimeCode("239"))
        assertFalse(looksLikeOneTimeCode("alexmorgan"))
        RecentLogins.forget(target)
    }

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

    @Test
    fun aLoginIsUpdatedOnlyWhenItBelongsToTheAppOrSite() {
        val gmail = login("Gmail", "https://mail.google.com").copy(username = "me@gmail.com")
        val bitwarden = login("Bitwarden", "https://vault.bitwarden.com")
        val keeper = Target(null, "com.callpod.android_apps.keeper")
        assertEquals(false, Matcher.belongs(gmail, keeper))
        val bitwardenApp = Target(null, "com.x8bit.bitwarden")
        assertEquals(true, Matcher.belongs(bitwarden, bitwardenApp))
        assertEquals(listOf("Bitwarden"), Matcher.rank(listOf(gmail, bitwarden), bitwardenApp).map { it.title })
        assertEquals(false, Matcher.linkable(gmail, keeper))
        assertEquals(true, Matcher.linkable(bitwarden, bitwardenApp))
        assertEquals(true, Matcher.belongs(login("Keeper", "androidapp://com.callpod.android_apps.keeper"), keeper))
    }

    @Test
    fun aLoginWithNoWebsiteIsLinkedToTheAppItIsPickedIn() {
        assertEquals(true, Matcher.linkable(login("Home", "androidapp://com.other.app"), Target(null, "com.example.app")))
        assertEquals(false, Matcher.linkable(login("Gmail", "https://mail.google.com"), Target(null, "com.example.app")))
    }

    @Test
    fun aSubdomainOfTheSameSiteBelongsToIt() {
        val google = login("Google", "https://google.com")
        val live = login("Live", "https://live.com")
        val atlassian = login("Atlassian", "https://atlassian.com")
        assertEquals(true, Matcher.belongs(google, Target("accounts.google.com", null)))
        assertEquals(true, Matcher.belongs(live, Target("login.live.com", null)))
        assertEquals(true, Matcher.belongs(atlassian, Target("id.atlassian.com", null)))
        assertEquals(true, Matcher.belongs(login("Gmail", "https://mail.google.com"), Target("google.com", null)))
        assertEquals(true, Matcher.belongs(login("One", "https://a.b.example.com"), Target("c.d.example.com", null)))
    }

    @Test
    fun wwwIsTheSameSiteOnBothSides() {
        val saved = login("Example", "https://www.example.com")
        val bare = login("Bare", "https://example.com")
        assertEquals(true, Matcher.belongs(saved, Target("example.com", null)))
        assertEquals(true, Matcher.belongs(bare, Target("www.example.com", null)))
        assertEquals(true, Matcher.belongs(saved, Target("www.example.com", null)))
        assertEquals(true, Matcher.belongs(login("Deep", "https://app.example.com"), Target("www.example.com", null)))
    }

    @Test
    fun anotherSiteDoesNotBelong() {
        val example = login("Example", "https://example.com")
        assertEquals(false, Matcher.belongs(example, Target("evil-example.com", null)))
        assertEquals(false, Matcher.belongs(example, Target("example.org", null)))
        assertEquals(false, Matcher.belongs(example, Target("example.co.uk", null)))
        assertEquals(false, Matcher.belongs(login("Mail", "https://mail.ru"), Target("mail.com", null)))
    }

    @Test
    fun twoSitesOnTheSameSharedHostDoNotBelongToEachOther() {
        val alice = login("Alice", "https://alice.github.io")
        assertEquals(true, Matcher.belongs(alice, Target("alice.github.io", null)))
        assertEquals(true, Matcher.belongs(alice, Target("blog.alice.github.io", null)))
        assertEquals(false, Matcher.belongs(alice, Target("bob.github.io", null)))
        assertEquals("alice.github.io", Matcher.base("blog.alice.github.io"))
        assertEquals("bob.gitlab.io", Matcher.base("bob.gitlab.io"))
        assertEquals(false, Matcher.belongs(login("Vercel", "https://one.vercel.app"), Target("two.vercel.app", null)))
        assertEquals(true, Matcher.belongs(login("Netlify", "https://shop.netlify.app"), Target("www.shop.netlify.app", null)))
        assertEquals(false, Matcher.belongs(login("Github", "https://github.com"), Target("alice.github.io", null)))
    }

    @Test
    fun neighboursUnderAPublicSuffixNeverShareALogin() {
        for (suffix in listOf("myshopify.com", "me.uk", "workers.dev", "s3.amazonaws.com", "ngrok-free.app")) {
            val alice = login("Alice", "https://alice.$suffix")
            val bob = Target("bob.$suffix", "com.android.chrome")
            assertEquals(suffix, emptyList<Entry>(), Matcher.rank(listOf(alice), bob))
            assertEquals(suffix, emptyList<Entry>(), Matcher.offered(listOf(alice), bob, false, null, null, null))
            assertEquals("a password typed at $suffix never lands in the login of a neighbour", false, Matcher.belongs(alice, bob))
            assertEquals(suffix, listOf("Alice"), Matcher.rank(listOf(alice), Target("admin.alice.$suffix", "com.android.chrome")).map { it.title })
        }
        assertEquals("Alice", Matcher.title(Target("alice.myshopify.com", null)))
    }

    @Test
    fun anAppTargetBelongsToTheSameAppOnly() {
        val keeper = Target(null, "com.callpod.android_apps.keeper")
        val gmail = login("Gmail", "https://mail.google.com")
        assertEquals(false, Matcher.belongs(gmail, keeper))
        assertEquals(true, Matcher.belongs(login("Keeper", "androidapp://com.callpod.android_apps.keeper"), keeper))
        assertEquals(true, Matcher.belongs(login("Bitwarden", "https://vault.bitwarden.com"), Target(null, "com.x8bit.bitwarden")))
    }

    @Test
    fun aTypedLoginOfTheAppThatOpensACustomTabIsFoundForTheSite() {
        val now = 1_800_000_000_000L
        val app = Target(null, "com.x8bit.bitwarden")
        RecentLogins.forget(app)
        RecentLogins.remember(app, "owner@bitwarden.test", now = now)
        assertEquals("owner@bitwarden.test", RecentLogins.fromApp("vault.bitwarden.com", now + 1_000))
        assertEquals(null, RecentLogins.fromApp("shop.example.com", now + 1_000))
        assertEquals(listOf("com.x8bit.bitwarden"), Matcher.packagesFor("vault.bitwarden.com", listOf("com.x8bit.bitwarden", "org.mozilla.firefox")))
        RecentLogins.forget(app)
    }

    @Test
    fun anAppSavedLoginMatchesTheVerifiedWebPagesOfItsApp() {
        val trello = login("Trello", "androidapp://com.trello")
        val idp = Target("id.atlassian.com", "com.android.chrome")
        assertEquals(emptyList<String>(), Matcher.rank(listOf(trello), idp).map { it.title })
        val verified: (String) -> Collection<String> = { packageName -> if (packageName == "com.trello") listOf("atlassian.com", "trello.com") else emptyList() }
        assertEquals(listOf("Trello"), Matcher.rank(listOf(trello), idp, verified).map { it.title })
        assertEquals(true, Matcher.belongs(trello, idp, verified))
        assertEquals(emptyList<String>(), Matcher.rank(listOf(trello), Target("id.example.com", "com.android.chrome"), verified).map { it.title })
        assertEquals(false, Matcher.belongs(trello, Target("id.example.com", "com.android.chrome"), verified))
    }

    @Test
    fun aBrowserTargetIsNamedAfterTheWebsiteNotTheBrowser() {
        BrowserDomains.remember("com.android.chrome", "www.figma.com", now = 1_000)
        assertEquals("www.figma.com", BrowserDomains.recent("com.android.chrome", now = 2_000))
        assertEquals(null, BrowserDomains.recent("com.android.chrome", now = 2_000 + 16 * 60_000L))
        assertEquals("Figma", Matcher.title(Target("www.figma.com", "com.android.chrome")))
        assertEquals("https://figma.com", Matcher.url(Target("figma.com", "com.android.chrome")))
    }
}
