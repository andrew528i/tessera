import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayContext"

    function contextOrder(contextEntries, caption, resourceClass = "firefox", query = "", group = "") {
        root.setEntries(contextEntries, [...new Set(contextEntries.map(entry => entry.group))].sort())
        root.currentGroup = group
        root.setTargetContext(caption, resourceClass, resourceClass)
        open(query)
        return entryPaths()
    }

    function site(title, url, path) {
        return withChanges(entries[0], { "title": title, "url": url, "path": path, "hasTotp": false, "recent": 0 })
    }

    function test_context_domain_precedes_title_and_recents_without_hiding_entries() {
        const withoutUrl = withChanges(entries[0], { "path": "/Work/GitHub without URL", "url": "", "hasTotp": false })
        entries[1].recent = now()
        root.setEntries(entries.concat([withoutUrl]), ["Personal", "Work"])
        root.setTargetContext("GitHub - Mozilla Firefox", "firefox", "firefox")
        open("")

        compare(entryPaths(), ["/Work/GitHub", "/Work/GitHub without URL", "/Work/GitLab", "/Personal/Mail"])
    }

    function test_context_normalizes_url_and_keeps_duplicate_matches_stable() {
        const same = [
            withChanges(entries[0], { "title": "Same", "path": "/other", "url": "https://notgithub.com" }),
            withChanges(entries[0], { "title": "Same", "path": "/first", "url": "https://github.com/login" }),
            withChanges(entries[0], { "title": "Same", "path": "/second", "url": "HTTPS://WWW.GitHub.COM:8443/login" }),
            withChanges(entries[0], { "title": "Same", "path": "/third", "url": "https://gist.github.com/path" })
        ]
        compare(contextOrder(same, "https://WWW.GitHub.COM:443/login"), ["/first", "/second", "/third", "/other"])
    }

    function test_context_title_matches_app_metadata_when_entry_has_no_url() {
        const appEntry = withChanges(entries[0], { "title": "Tessera", "path": "/App", "url": "", "recent": 0 })
        const recentEntry = withChanges(entries[1], { "title": "Recent", "path": "/Recent", "url": "", "recent": now() })
        compare(contextOrder([recentEntry, appEntry], "Unrelated caption", "tessera"), ["/App", "/Recent"])
    }

    function test_explicit_query_ignores_generic_target_title() {
        root.setTargetContext("GitHub - Mozilla Firefox", "firefox", "firefox")
        open("gitlab")
        root.choose("password", "type")

        compare(selectedValues, [["/Work/GitLab", "password", "type"]])
    }

    function test_target_change_resorts_on_open_and_unknown_target_falls_back_to_recents() {
        entries[2].recent = now()
        root.setEntries(entries, ["Personal", "Work"])
        root.setTargetContext("GitHub", "firefox", "firefox")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Work/GitHub")

        root.setTargetContext("GitLab", "firefox", "firefox")
        settle()
        compare(root.currentEntry().path, "/Work/GitHub")
        root.hide()
        root.openOverlay("")
        compare(root.currentEntry().path, "/Work/GitLab")

        root.hide()
        root.setTargetContext("", "", "")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Personal/Mail")
        compare(entryPaths().length, 3)
    }

    function test_context_ignores_the_browser_name_subdomains_and_short_titles() {
        const github = site("GitHub", "https://github.com", "/github")
        const account = site("Firefox", "https://accounts.firefox.com", "/firefox")
        const yandex = site("Yandex ID", "https://accounts.yandex.ru", "/yandex")
        const short = site("Go", "", "/go")
        compare(contextOrder([account, github], "Pull requests · GitHub — Mozilla Firefox"), ["/github", "/firefox"])
        compare(contextOrder([yandex, short, github], "Accounts · Go to file · GitHub — Mozilla Firefox"), ["/github", "/go", "/yandex"])
        compare(contextOrder([github, account], "New Tab — Mozilla Firefox"), ["/firefox", "/github"])
    }

    function test_context_skips_addresses_that_are_not_web_sites() {
        const addresses = [
            site("Android", "androidapp://com.github.android", "/android"),
            site("Reference", "{REF:U@I:0123456789ABCDEF}", "/reference"),
            site("Router", "http://192.168.1.1", "/router"),
            site("Bank", "https://bank.co.uk/login", "/bank")
        ]
        compare(contextOrder(addresses, "I have 192 messages from com and github"), ["/android", "/bank", "/reference", "/router"])
        compare(contextOrder(addresses, "Welcome to Bank — online banking"), ["/bank", "/android", "/reference", "/router"])
    }

    function test_context_words_are_split_by_any_punctuation() {
        const github = withChanges(entries[0], { "path": "/github", "hasTotp": false })
        const gitlab = withChanges(entries[1], { "path": "/gitlab" })
        for (const caption of ["Issues·GitHub", "GitHub — …", "🔥GitHub🔥", "«GitHub»"]) {
            compare(contextOrder([gitlab, github], caption), ["/github", "/gitlab"], caption)
        }
    }

    function test_context_breaks_ties_of_a_typed_query() {
        const github = withChanges(entries[0], { "path": "/github", "hasTotp": false })
        const gitlab = withChanges(entries[1], { "path": "/gitlab" })
        compare(contextOrder([github, gitlab], "Merge requests · GitLab", "firefox", "git"), ["/gitlab", "/github"])
        compare(contextOrder([github, gitlab], "Pull requests · GitHub", "firefox", "git"), ["/github", "/gitlab"])
    }

    function test_groups_keep_alphabetical_order_instead_of_recents() {
        const github = withChanges(entries[0], { "path": "/github", "hasTotp": false, "recent": 0 })
        const gitlab = withChanges(entries[1], { "path": "/gitlab", "recent": now() })
        compare(contextOrder([github, gitlab], "", "", "", "Work"), ["/github", "/gitlab"])
        compare(contextOrder([github, gitlab], "", ""), ["/gitlab", "/github"])
    }
}
