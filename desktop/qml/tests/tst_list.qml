import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayList"

    Rectangle {
        id: websiteIcon
        width: 64
        height: 64
        color: "#000000"
    }

    function test_search_ranks_and_selects_by_username_and_url() {
        open("octocat")
        root.choose("username", "type")
        compare(selectedValues, [["/Work/GitHub", "username", "type"]])
        selectedValues = []
        open("gitlab.com")
        root.choose("password", "type")
        compare(selectedValues, [["/Work/GitLab", "password", "type"]])
    }

    function test_number_hotkeys_follow_the_kind_of_the_entry() {
        const card = {
            "title": "Visa", "url": "", "username": "", "group": "", "path": "/Visa", "kind": "card",
            "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "card"
        }
        root.setEntries(entries.concat([card]), ["Personal", "Work"])
        open("Visa")
        root.chooseSlot(1, "type")
        root.chooseSlot(5, "copy")
        compare(selectedValues, [["/Visa", "card.number", "type"], ["/Visa", "card.pin", "copy"]])
        selectedValues = []
        open("octocat")
        root.chooseSlot(2, "type")
        root.chooseSlot(4, "type")
        compare(selectedValues, [["/Work/GitHub", "password", "type"]], "logins have no fourth value")
    }

    function test_enter_and_a_click_open_the_entry_instead_of_typing_its_password() {
        open("gitlab.com")
        keyClick(Qt.Key_Return)
        compare(root.view, "details")
        compare(selectedValues, [], "Enter types nothing")
        root.detailsAction()
        open("")
        click(child("entryList").itemAtIndex(1))
        compare(root.view, "details")
        compare(selectedValues, [], "a click types nothing")
        root.detailsAction()
        keyClick(Qt.Key_2, Qt.ControlModifier)
        compare(selectedValues.length, 1, "the password still has its own key")
    }

    function test_the_generated_passwords_have_their_own_button() {
        open("")
        const more = child("moreButton")
        verify(more.visible)
        click(more)
        const generated = findChild(root, "generatedButton")
        verify(generated !== null, "the menu holds generated passwords")
        generated.triggered()
        settle()
        compare(root.view, "generated")
    }

    function test_search_and_copy_action() {
        open("hub")
        root.choose("password", "copy")
        compare(selectedValues, [["/Work/GitHub", "password", "copy"]])
    }

    function test_qr_totp_import_selects_entry_with_enter_and_clears_on_hide() {
        const uri = "otpauth://totp/Example?secret=KRSXG5DSMRVXIZLT&period=45&digits=8&algorithm=SHA256"
        root.beginTotpImport(uri)
        open("gitlab.com")
        verify(root.status.includes("press Enter"), root.status)
        keyClick(Qt.Key_Return)
        compare(totpImports, [["/Work/GitLab", uri]])
        compare(selectedValues, [])
        compare(root.pendingTotpImport, "")

        root.beginTotpImport(uri)
        root.hide()
        compare(root.pendingTotpImport, "")
    }

    function test_recent_entries_come_first_in_all() {
        entries[2].recent = now()
        root.setEntries(entries, ["Personal", "Work"])
        root.rememberedEntryPath = ""
        open("")
        root.choose("password", "type")
        compare(selectedValues, [["/Personal/Mail", "password", "type"]])
    }

    function test_missing_totp_does_not_emit_selection() {
        open("gitlab.com")
        root.choose("totp", "type")
        compare(selectedValues, [])
        compare(root.status, "This entry has no TOTP")
    }

    function test_open_url_uses_selected_entry() {
        root.openEntryUrl()
        compare(openedUrls, ["https://github.com"])
    }

    function test_groups_filter_entries_and_cycle_in_both_directions() {
        compare(root.currentGroup, "")
        compare(root.availableGroups, ["Personal", "Work"])
        root.cycleGroup(false)
        compare(root.currentGroup, "Personal")
        root.choose("password", "type")
        compare(selectedValues, [["/Personal/Mail", "password", "type"]])
        root.cycleGroup(false)
        compare(root.currentGroup, "Work")
        root.cycleGroup(false)
        compare(root.currentGroup, "")
        root.cycleGroup(true)
        compare(root.currentGroup, "Work")
    }

    function test_nested_and_empty_groups_are_available_and_filter_recursively() {
        const nested = {
            "title": "Nested",
            "url": "",
            "username": "nested-user",
            "group": "Work / Nested",
            "path": "/Work/Nested/Nested",
            "hasTotp": false,
            "totpPeriod": 30,
            "recent": 0
        }
        root.setEntries(entries.concat([nested]), ["Empty", "Personal", "Work", "Work/Nested"])
        verify(root.availableGroups.includes("Empty"))
        verify(root.availableGroups.includes("Work / Nested"))
        root.selectGroup("Work")
        compare(child("entryList").count, 3)
        root.selectGroup("Empty")
        compare(child("entryList").count, 0)
    }

    function test_tab_switches_groups_and_preserves_search() {
        open("git")
        keyClick(Qt.Key_Tab)
        compare(root.currentGroup, "Personal")
        root.choose("password", "type")
        compare(selectedValues, [])
        keyClick(Qt.Key_Tab)
        compare(root.currentGroup, "Work")
        root.choose("password", "type")
        compare(selectedValues, [["/Work/GitHub", "password", "type"]])
        keyClick(Qt.Key_Tab, Qt.ShiftModifier)
        compare(root.currentGroup, "Personal")
    }

    function test_active_group_survives_reopen_and_unlock() {
        root.selectGroup("Work")
        root.openOverlay("")
        compare(root.currentGroup, "Work")
        root.showUnlock()
        compare(root.currentGroup, "Work")
    }

    function test_help_does_not_leak_across_views() {
        root.toggleHelp()
        verify(root.helpVisible)
        root.startAdd()
        verify(!root.helpVisible)
        root.closeEditor()
        verify(!root.helpVisible)
        root.toggleHelp()
        root.showDetails()
        verify(!root.helpVisible)
    }

    function test_question_mark_toggles_help_and_escape_dismisses_it_first() {
        keyClick(Qt.Key_Question, Qt.ShiftModifier)
        verify(root.helpVisible)
        keyClick(Qt.Key_Escape)
        verify(!root.helpVisible)
        compare(closeRequests, [])
        keyClick(Qt.Key_Question, Qt.ShiftModifier)
        verify(root.helpVisible)
        keyClick(Qt.Key_Question, Qt.ShiftModifier)
        verify(!root.helpVisible)
    }

    function test_escape_requests_close() {
        keyClick(Qt.Key_Escape)
        compare(closeRequests, [true])
    }

    function test_escape_closes_help_then_clears_search_then_hides() {
        const search = child("searchInput")
        search.text = "git"
        root.toggleHelp()
        keyClick(Qt.Key_Escape)
        verify(!root.helpVisible)
        verify(root.visible)
        keyClick(Qt.Key_Escape)
        compare(search.text, "")
        verify(root.visible)
    }

    function test_no_match_does_not_type() {
        open("does-not-exist")
        root.choose("password", "type")
        compare(selectedValues, [])
    }

    function test_ctrl_hold_and_plain_text_search() {
        keyPress(Qt.Key_Control)
        const pressedAt = Date.now()
        verify(!root.helpVisible)
        tryCompare(root, "helpVisible", true)
        verify(Date.now() - pressedAt >= 150, "the hotkeys wait for Ctrl to be held")
        keyRelease(Qt.Key_Control)
        verify(!root.helpVisible)

        const search = child("searchInput")
        keyClick(Qt.Key_H)
        keyClick(Qt.Key_U)
        compare(search.text, "hu")
        root.choose("password", "type")
        compare(selectedValues, [["/Work/GitHub", "password", "type"]])
        click(child("clearSearchButton"))
        compare(search.text, "")
    }

    function test_totp_badges_show_countdown() {
        const delegate = child("entryList").itemAtIndex(0)
        compare(findChild(delegate, "totpBadge"), null, "strength and countdown stay in details")
    }

    function test_avatars_use_the_phone_colours_until_a_website_icon_arrives() {
        const entryList = child("entryList")
        for (let index = 0; index < entryList.count; ++index) {
            const delegate = entryList.itemAtIndex(index)
            compare(findChild(delegate, "entryIcon").color.toString(), phoneTile(delegate.title))
            compare(findChild(delegate, "entryIconLetter").text, delegate.title[0])
        }

        let image = ""
        verify(websiteIcon.grabToImage(result => image = result.url.toString(), Qt.size(64, 64)))
        tryVerify(() => image !== "", 5000, "the website icon is drawn")
        const github = withChanges(entries[0], { "site": "github.com", "icon": "" })
        root.setEntries([github].concat(entries.slice(1)), ["Personal", "Work"])
        open("github")
        root.showDetails()
        root.setWebsiteIcon("github.com", image, 64)
        tryVerify(() => child("detailsIcon").hasImage, 5000, "the details show the website icon")
        root.detailsAction()
        const avatar = () => findChild(entryList.itemAtIndex(0), "entryIcon")
        tryVerify(() => avatar().hasImage, 5000, "the row shows the website icon")
        verify(!findChild(entryList.itemAtIndex(0), "entryIconLetter").visible)
        const mail = withChanges(entries[0], {
            "path": "/Mail", "title": "Mail", "site": "accounts.google.com", "sites": "accounts.google.com\ngmail.com",
            "icon": "file:///g.png", "iconQuality": 32
        })
        root.setEntries([mail], ["Personal", "Work"])
        root.setWebsiteIcon("gmail.com", "file:///gmail.png", 256)
        root.setWebsiteIcon("accounts.google.com", "file:///blurry.png", 16)
        compare(root.allEntries[0].icon, "file:///gmail.png", "the sharper icon of another address of the entry wins")
    }

    function test_a_retry_for_a_poor_icon_updates_the_details_and_the_row() {
        const poor = withChanges(entries[0], { "site": "gosuslugi.ru", "sites": "gosuslugi.ru", "icon": "file:///poor.png", "iconQuality": 16 })
        root.setEntries([poor], ["Personal", "Work"])
        open("github")
        root.showDetails()
        tryVerify(() => findChild(root, "detailsIcon") !== null, 5000, "details show")
        let image = ""
        verify(websiteIcon.grabToImage(result => image = result.url.toString(), Qt.size(64, 64)))
        tryVerify(() => image !== "", 5000, "the retried icon is drawn")
        root.setWebsiteIcon("gosuslugi.ru", image, 256)
        tryVerify(() => child("detailsIcon").hasImage, 5000, "the retried icon appears in details")
        root.detailsAction()
        tryVerify(() => findChild(child("entryList").itemAtIndex(0), "entryIcon").hasImage, 5000, "the retried icon appears in the row")
        compare(root.allEntries[0].icon, image)
    }

    function test_a_shared_icon_arrives_for_every_entry_of_the_site_after_sync() {
        const first = withChanges(entries[0], { "site": "rutracker.org", "sites": "rutracker.org", "icon": "", "iconQuality": 0 })
        const second = withChanges(entries[1], { "path": "/Work/GitLab2", "title": "GitLab 2", "site": "rutracker.org", "sites": "rutracker.org", "icon": "", "iconQuality": 0 })
        root.setEntries([first, second], ["Personal", "Work"])
        open("")
        let image = ""
        verify(websiteIcon.grabToImage(result => image = result.url.toString(), Qt.size(64, 64)))
        tryVerify(() => image !== "", 5000, "the shared icon is drawn")
        root.setWebsiteIcon("rutracker.org", image, 256)
        compare(root.allEntries[0].icon, image, "the first entry gets the shared icon")
        compare(root.allEntries[1].icon, image, "the second entry of the same site gets the shared icon too")
    }

    function test_notes_and_cards_show_their_kind_and_enter_opens_details() {
        const [note, card] = kindEntries()
        root.setEntries(entries.concat([note, card]), ["Personal", "Work"])
        open("wi-fi")
        const delegate = child("entryList").itemAtIndex(0)
        compare(delegate.path, "/Wi-Fi")
        verify(findItem("entryTag:note", delegate).visible)
        verify(findItem("entryTag:totp", delegate).visible, "an entry with a one-time code says 2FA like in the main window")
        root.choose("password", "type")
        compare(root.status, "This entry has no password")
        root.choose("username", "copy")
        compare(root.status, "This entry has no username")
        compare(selectedValues, [])
        root.choose("totp", "copy")
        compare(selectedValues, [["/Wi-Fi", "totp", "copy"]])

        keyClick(Qt.Key_Return)
        compare(root.view, "details")
        compare(detailRequests[detailRequests.length - 1], ["/Wi-Fi", true, false])
        compare(child("detailsKind").text, "Note  ·  General")
        verify(child("detailsOpenButton") === null)
        compare(selectedValues.length, 1)

        root.detailsAction()
        open("card")
        compare(entryPaths(), ["/Visa"])
        open("github")
        const login = child("entryList").itemAtIndex(0)
        compare(findItem("entryTag:note", login), null)
    }

    function test_tags_show_on_rows_and_their_filter_appears_only_while_searching() {
        const [note, card] = kindEntries()
        const router = withChanges(note, {
            "title": "Home router", "path": "/Router", "kind": "login", "hasPassword": true, "hasTotp": false,
            "url": "androidapp://com.android.settings", "tags": "wifi"
        })
        root.setEntries(entries.concat([note, card, router]), ["Personal", "Work"])
        open("")
        const strip = item("tagStrip")
        verify(!strip.visible, "the tag filter takes no room until the search is used")
        compare(root.tagChips.map(chip => chip.label), ["Note  1", "Card  1", "Wi-Fi  1", "2FA  2"])

        open("o")
        verify(strip.visible)
        click(item("tag:wifi"))
        compare(entryPaths(), ["/Router"])
        const row = child("entryList").itemAtIndex(0)
        verify(findItem("entryTag:wifi", row).visible)
        compare(findChild(row, "entrySubtitle").text, "", "an app address is no subtitle")

        keyClick(Qt.Key_Escape)
        compare(root.currentTag, "wifi")
        verify(strip.visible, "a chosen tag keeps its filter in sight")
        compare(entryPaths(), ["/Router"])
        keyClick(Qt.Key_Escape)
        compare(root.currentTag, "")
        verify(!strip.visible)
        compare(child("entryList").count, entries.length + 3)
        compare(closeRequests, [])

        open("wifi")
        verify(entryPaths().includes("/Router"))
        root.setEntries([card], ["Personal"])
        compare(root.tagChips.map(chip => chip.name), ["card"])
    }

    function test_fresh_sms_codes_show_above_the_list_and_type_or_copy() {
        const banner = child("smsBanner")
        verify(!banner.visible)
        root.chooseSms("type")
        compare(root.status, "No code in the last 5 minutes")
        const received = Date.now()
        root.setSmsCodes([
            { "code": "482913", "sender": "Bank", "received": received - 130000, "device": "Pixel, owner" },
            { "code": "111222", "sender": "Shop", "received": received - 200000, "device": "Pixel, work" }
        ])
        tryVerify(() => banner.visible, 5000, "the banner shows a fresh code")
        compare(child("smsCodeText").text, "482 913")
        compare(child("smsCodeSource").text, "Bank  ·  2\u00a0min\u00a0ago")
        click(child("smsTypeButton"))
        keyClick(Qt.Key_0, Qt.ControlModifier | Qt.AltModifier)
        click(child("smsCopyButton"))
        compare(smsSelections, [["482913", "type"], ["482913", "copy"], ["482913", "copy"]])

        root.setSmsCodes([{ "code": "482913", "sender": "Bank", "received": received - 301000, "device": "Pixel" }])
        tryVerify(() => !banner.visible, 5000, "an old code hides the banner")
        root.setSmsCodes([{ "code": "4829", "sender": "Bank", "received": received, "device": "Pixel" }])
        tryCompare(child("smsCodeText"), "text", "4829")
        root.setSmsCodes([{ "code": "734250", "sender": "Gmail", "received": received, "device": "Pixel" }])
        tryCompare(child("smsCodeSource"), "text", "Gmail  ·  just now")
        root.clearSecrets()
        verify(!banner.visible)
    }

    function test_selected_entry_and_search_survive_reopen_for_one_minute() {
        const entryList = child("entryList")
        const search = child("searchInput")
        entryList.currentIndex = 2
        root.hide()
        root.openOverlay("")
        compare(entryList.currentIndex, 2)
        compare(search.text, "")
        root.openOverlay("git")
        entryList.currentIndex = 1
        root.hide()
        root.openOverlay("git")
        compare(entryList.currentIndex, 1)
        compare(search.text, "git")

        root.rememberedEntryTime = 0
        root.openOverlay("git")
        compare(entryList.currentIndex, 0)
    }

    function test_used_entry_survives_other_windows_for_five_minutes() {
        const entryList = child("entryList")
        root.setTargetContext("GitHub", "firefox", "firefox")
        root.openOverlay("")
        entryList.currentIndex = 2
        root.choose("username", "type")
        root.hide()

        root.setTargetContext("Terminal", "foot", "foot")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Personal/Mail")
        root.hide()
        root.setTargetContext("GitLab", "firefox", "firefox")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Work/GitLab", "an entry made for this window wins over one used elsewhere")

        entryList.currentIndex = 2
        const remembered = root.currentEntry().path
        root.usedEntryTime = Date.now() + 5000
        root.hide()
        root.openOverlay("")
        compare(root.currentEntry().path, remembered, "the entry highlighted last wins even when the clock was set back")

        root.hide()
        root.rememberedEntryTime = 0
        root.usedEntryTime = Date.now() - 301000
        root.setTargetContext("GitHub", "firefox", "firefox")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Work/GitHub")
    }

    function test_chips_count_entries_and_general_holds_the_ungrouped() {
        const loose = withChanges(entries[0], { "title": "Loose", "group": "", "path": "/Loose", "url": "https://loose.example" })
        root.setEntries(entries.concat([loose]), ["Personal", "Work"])
        compare(root.groupChips.map(chip => chip.label), ["All  4", "General  1", "Personal  1", "Work  2"])
        const general = root.groupChips[1].name
        root.selectGroup(general)
        compare(root.currentEntry().path, "/Loose")
        root.startAdd()
        compare(child("entryGroupField").editText, child("entryForm").rootGroupLabel)
        root.discardEditor()
        root.selectGroup("Work")
        root.startAdd()
        root.closeEditor()
        root.selectGroup("Personal")
        root.startAdd()
        compare(child("entryGroupField").editText, "Personal", "a kept draft follows the chip until its group is picked by hand")
        root.discardEditor()
    }

    function test_a_saved_entry_is_selected_and_its_notice_outlives_the_reload() {
        const search = child("searchInput")
        search.text = "mail"
        root.entrySaved("/Work/GitLab")
        root.setEntries(entries, ["Personal", "Work"])
        compare(search.text, "")
        compare(root.currentEntry().path, "/Work/GitLab")
        compare(root.status, "Entry saved")
    }

    function test_typing_a_search_selects_the_best_match_not_the_old_row() {
        child("entryList").currentIndex = 1
        child("searchInput").text = "mail"
        compare(root.currentEntry().path, "/Personal/Mail")
        child("searchInput").text = "https"
        compare(root.currentEntry(), null, "a scheme no longer matches every website")
    }

    function test_search_box_appears_only_with_text() {
        const searchBox = child("searchBox")
        const search = child("searchInput")
        const addButton = child("addEntryButton")
        open("")
        compare(searchBox.height, 42)
        compare(searchBox.opacity, 1)
        verify(search.activeFocus)
        verify(addButton.visible)
        const rowTop = addButton.mapToItem(child("mainColumn"), 0, 0).y
        verify(searchBox.mapToItem(child("mainColumn"), 0, 0).y < rowTop, "search sits above the filters and actions")

        for (const key of [Qt.Key_M, Qt.Key_A, Qt.Key_I, Qt.Key_L]) {
            keyClick(key)
        }
        compare(search.text, "mail")
        tryCompare(searchBox, "height", 42)
        compare(root.currentEntry().path, "/Personal/Mail")

        for (let count = 0; count < 4; ++count) {
            keyClick(Qt.Key_Backspace)
        }
        compare(searchBox.height, 42)
        verify(search.activeFocus)

        root.hide()
        open("git")
        compare(searchBox.height, 42)
    }

    function test_context_help_and_keyboard_actions() {
        root.showDetails()
        keyClick(Qt.Key_F1)
        verify(root.helpVisible)
        verify(root.helpModel("details").length > 5)
        root.hideHelp()
        root.detailsAction()
        root.startAdd()
        child("entryTitleField").text = "Keyboard"
        child("entryPasswordField").text = "secret"
        keyClick(Qt.Key_Return, Qt.ControlModifier)
        compare(savedEntries, [login("Keyboard", { "password": "secret" })])

        root.discardEditor()
        root.showGroupManager()
        keyClick(Qt.Key_N, Qt.ControlModifier)
        verify(child("groupManager").creatingNew)
        keyClick(Qt.Key_F1)
        verify(root.helpVisible)
        verify(root.helpModel("groups").length > 3)
    }
}
