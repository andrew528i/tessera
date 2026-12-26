import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayEditor"

    function test_editor_draft_survives_hide_and_reopen() {
        root.startAdd()
        compare(root.view, "editor")
        root.generatedPassword("generated-secret")
        root.hide()
        open("")
        compare(root.view, "editor")
        root.discardEditor()
        compare(root.view, "list")
    }

    function test_details_and_edit_password_loading() {
        root.showDetails()
        compare(root.view, "details")
        root.startEdit(entries[0])
        compare(root.view, "editor")
        verify(root.loading)
        loadEditor(entries[0])
        verify(!root.loading)
        root.discardEditor()
    }

    function test_editor_qr_button_hides_overlay_and_fills_current_draft() {
        const original = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        const imported = "otpauth://totp/Imported?secret=KRSXG5DSMRVXIZLT&period=45&digits=8&algorithm=SHA256"
        root.startEdit(withChanges(entries[0], { "icon": "qrc:/github.png" }))
        loadEditor(entries[0], "secret", original)
        compare(child("entryForm").iconSource, "qrc:/github.png", "the editor shows the entry's own icon")
        const button = child("entryTotpQrButton")
        verify(findChild(button, "buttonGlyph").visible, "the QR button draws the theme icon")
        compare(button.Accessible.name, "Read a QR code from the screen")
        let captures = []
        root.editorTotpCaptureRequested.connect((path, site, oldTotp) => captures.push([path, site, oldTotp]))
        child("entryFormFlick").reveal(button)
        click(button)
        compare(captures, [["/Work/GitHub", "GitHub", original]])

        root.loading = true
        root.hide()
        const saves = savedEntries.length
        root.setEditorTotp("/Work/GitHub", imported, false, "", "", "GitHub")
        settle()
        const form = child("entryForm")
        verify(root.visible)
        compare(form.totpUri, imported)
        compare(savedEntries.length, saves + 1, "a read 2FA code saves the entry right away")
        const saved = savedEntries[savedEntries.length - 1]
        compare(saved.capturedTotp, true)
        compare(saved.otherChanges, false, "nothing else was edited")
        compare(saved.values.totp, imported)
        compare(form.originalSnapshot, "snapshot /Work/GitHub")
        compare(child("entryPasswordField").text, "secret")
        compare(child("entryTotpPeriod").value, 45)
        compare(child("entryTotpDigits").value, 8)
        compare(child("entryTotpAlgorithm").currentText, "SHA256")
    }

    function test_the_editor_shows_the_icon_the_list_and_details_show_even_when_it_arrives_late() {
        const github = withChanges(entries[0], { "site": "github.com", "icon": "" })
        root.setEntries([github].concat(entries.slice(1)), ["Personal", "Work"])
        open("github")
        root.showDetails()
        root.setDetails(github.path, [field("username", "Username", "octocat")], [], "", 0)
        root.setWebsiteIcon("github.com", "file:///github.png", 64)
        compare(child("entryDetails").icon, "file:///github.png")
        root.editDetails()
        compare(root.view, "editor")
        compare(child("entryForm").iconSource, "file:///github.png", "editing from the details keeps their icon")
        root.discardEditor()
        settle()
        const other = withChanges(entries[1], { "site": "gitlab.com", "icon": "" })
        root.setEntries([github, other], ["Personal", "Work"])
        root.startEdit(other)
        compare(child("entryForm").iconSource, "", "no icon is known yet")
        root.setWebsiteIcon("gitlab.com", "file:///gitlab.png", 64)
        compare(child("entryForm").iconSource, "file:///gitlab.png", "an icon that arrives while editing shows up")
        root.discardEditor()
    }

    function test_replacing_a_saved_code_asks_first_with_both_accounts() {
        const original = "otpauth://totp/Google:old%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google"
        const imported = "otpauth://totp/Google:new%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google"
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", original)
        root.setEditorTotp("/Work/GitHub", imported, true, "old@example.com", "new@example.com", "Google")
        settle()
        const form = child("entryForm")
        const dialog = findChild(form, "totpReplaceDialog")
        verify(dialog !== null && dialog.visible)
        verify(dialog.title.indexOf("new@example.com") >= 0, dialog.title)
        verify(dialog.title.indexOf("Google") >= 0, dialog.title)
        verify(findChild(dialog, "totpReplaceMessage").text.indexOf("old@example.com") >= 0)
        verifyDialogInPanel(dialog)
        const panel = child("panel")
        verify(Math.abs(dialog.x + dialog.width / 2 - (panel.x + panel.width / 2)) <= 1, "the confirmation is centered over the panel")
        verify(Math.abs(dialog.y + dialog.height / 2 - (panel.y + panel.height / 2)) <= 1 || dialog.y === panel.y, "the confirmation is vertically centered over the panel")
        const replaceButton = findChild(dialog, "totpReplaceAccept")
        const keepButton = findChild(dialog, "totpReplaceReject")
        compare(replaceButton.text, "Replace")
        compare(keepButton.text, "Keep the old one")
        compare(replaceButton.variant, "primary")
        compare(form.totpUri, original, "nothing changes before the answer")
        let rejected = 0
        form.totpDiscarded.connect(() => ++rejected)
        keepButton.clicked()
        settle()
        compare(form.totpUri, original)
        compare(rejected, 1)
        root.setEditorTotp("/Work/GitHub", imported, true, "old@example.com", "new@example.com", "Google")
        settle()
        findChild(form, "totpReplaceDialog").accept()
        settle()
        compare(form.totpUri, imported)
        root.discardEditor()
    }

    function test_saving_a_different_saved_code_asks_first_and_keeps_the_old_one_on_cancel() {
        const original = "otpauth://totp/GitHub:octocat?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"
        const next = "otpauth://totp/GitLab:other%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=GitLab"
        root.totpReplacement = (oldValue, newValue, site) => {
            compare(oldValue, original)
            compare(newValue, next)
            compare(site, "GitHub")
            return JSON.stringify({ "oldAccount": "octocat", "newAccount": "other@example.com" })
        }
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", original)
        const form = child("entryForm")
        child("entryTotpField").text = next
        settle()
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries, [], "nothing is saved before the answer")
        const dialog = findChild(form, "totpReplaceDialog")
        verify(dialog !== null && dialog.visible)
        verify(dialog.title.indexOf("other@example.com") >= 0, dialog.title)
        verify(dialog.title.indexOf("GitHub") >= 0, dialog.title)
        verify(findChild(dialog, "totpReplaceMessage").text.indexOf("octocat") >= 0)
        compare(findChild(dialog, "totpReplaceAccept").text, "Replace")
        compare(findChild(dialog, "totpReplaceReject").text, "Keep the old one")
        findChild(dialog, "totpReplaceReject").clicked()
        settle()
        compare(savedEntries, [])
        click(child("saveEntryButton"))
        settle()
        findChild(dialog, "totpReplaceAccept").clicked()
        settle()
        compare(savedEntries, [changed("GitHub", { "path": "/Work/GitHub", "group": "Work" }, { "totp": next })])
        root.discardEditor()
    }

    function test_a_capture_for_another_editor_is_offered_again_not_applied() {
        let reoffered = []
        root.totpReofferRequested.connect(uri => reoffered.push(uri))
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", totpUri)
        const imported = "otpauth://totp/Mail?secret=KRSXG5DSMRVXIZLT"
        root.setEditorTotp("/Work/GitLab", imported, false, "", "", "GitLab")
        compare(reoffered, [imported])
        compare(child("entryForm").totpUri, totpUri)
        root.discardEditor()
    }

    function test_add_button_generates_in_the_chosen_style_and_shows_the_password() {
        const add = child("addEntryButton")
        verify(add !== null)
        click(add)
        compare(root.view, "editor")
        const form = child("entryForm")

        click(child("generatePasswordButton"))
        root.generatorStyle = "letters"
        root.generatorLength = 3
        click(child("generatePasswordButton"))
        root.generatorStyle = "retro"
        click(child("generatePasswordButton"))
        compare(generatedValues, [["strong", 0], ["letters", 20], ["strong", 0]], "a stored choice the core cannot use falls back to a sane one")

        verify(form.showPassword, "a generated password is shown so it can be checked")
        click(child("passwordShowButton"))
        verify(!form.showPassword)
        click(child("passwordShowButton"))
        verify(form.showPassword)
    }

    function test_editor_tab_and_backtab_move_between_fields() {
        root.startAdd()
        compare(root.view, "editor")
        const title = child("entryTitleField")
        const username = child("entryUsernameField")
        const password = child("entryPasswordField")
        const url = child("entryUrlField")
        const group = child("entryGroupField")
        tryVerify(() => title.activeFocus, 3000, "a new entry starts in its title")
        verify(title.activeFocus)

        for (const expected of [group, username, password, url]) {
            keyClick(Qt.Key_Tab)
            tryVerify(() => expected.activeFocus, 5000, expected.objectName)
        }
        for (const expected of [password, username, group]) {
            keyClick(Qt.Key_Tab, Qt.ShiftModifier)
            tryVerify(() => expected.activeFocus, 5000, expected.objectName)
        }
        keyClick(Qt.Key_Tab, Qt.ShiftModifier)
        tryVerify(() => title.activeFocus, 5000, title.objectName)
        compare(root.view, "editor")
    }

    function test_save_and_cancel_discards_the_form() {
        click(child("addEntryButton"))
        child("entryTitleField").text = "New login"
        child("entryPasswordField").text = "secret"
        click(child("saveEntryButton"))
        compare(savedEntries, [login("New login", { "password": "secret" })])

        click(child("laterButton"))
        compare(root.view, "editor", "a changed draft needs a second press")
        verify(root.status.includes("again"), root.status)
        click(child("laterButton"))
        compare(root.view, "list")
        verify(!root.editorDraftAvailable)
        click(child("addEntryButton"))
        compare(root.view, "editor")
        compare(child("entryTitleField").text, "")
    }

    function test_several_websites_are_typed_as_separate_rows() {
        click(child("addEntryButton"))
        settle()
        child("entryTitleField").text = "Mail"
        const first = child("entryUrlField")
        first.forceActiveFocus()
        for (const character of "a.example.com") {
            keyClick(character)
        }
        click(child("entryAddWebsite"))
        settle()
        const second = child("entryUrlField1")
        verify(second !== null, "a second website row appears")
        verify(second.activeFocus, "typing goes on in the new row, not in the title")
        for (const character of "b.example.com") {
            keyClick(character)
        }
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries.length, 1)
        compare(savedEntries[0]["values"]["urls"], "a.example.com\nb.example.com")
        click(child("addEntryButton"))
        settle()
        child("entryTitleField").text = "Shop"
        child("entryUrlField").text = "shop.example.com"
        click(child("entryAddWebsite"))
        settle()
        child("entryUrlField1").text = "buy.example.com"
        click(child("entryRemoveWebsite:1"))
        settle()
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries.length, 2)
        compare(savedEntries[1]["values"]["urls"], "shop.example.com")
    }

    function test_totp_details_stay_behind_advanced_only_when_a_code_is_set() {
        click(child("addEntryButton"))
        settle()
        verify(child("totpCard").visible)
        verify(!child("totpOptionsButton").visible, "nothing technical is shown before a code is set")
        const totp = child("entryTotpField")
        compare(totp.placeholderText, "Secret")
        totp.text = "JBSWY3DPEHPK3PXP"
        settle()
        const options = child("totpOptionsButton")
        verify(options.visible)
        verify(!child("totpAdvancedPanel").visible, "period, digits and algorithm stay hidden by default")
        child("entryFormFlick").reveal(options)
        click(options)
        settle()
        tryVerify(() => child("totpAdvancedPanel").visible, 1000, "one tap reveals the technical options")
        compare(options.iconName, "chevronDown")
        click(options)
        settle()
        tryVerify(() => !child("totpAdvancedPanel").visible, 1000)
        totp.text = ""
        settle()
        verify(!options.visible, "the disclosure disappears when there is no code")
    }

    function test_totp_editor_accepts_uri_options_and_deletes_existing_totp() {
        click(child("addEntryButton"))
        child("entryTitleField").text = "TOTP login"
        child("entryPasswordField").text = "secret"
        const totp = child("entryTotpField")
        totp.forceActiveFocus()
        const uri = "otpauth://totp/Example?secret=KRSXG5DSMRVXIZLT&period=45&digits=7&algorithm=SHA512"
        totp.text = uri
        tryCompare(child("entryTotpPeriod"), "value", 45)
        compare(child("entryTotpDigits").value, 7)
        compare(child("entryTotpAlgorithm").currentText, "SHA512")
        click(child("saveEntryButton"))
        compare(savedEntries, [
            login("TOTP login", { "password": "secret", "totp": uri, "period": 45, "digits": 7, "algorithm": "SHA512" })
        ])

        savedEntries = []
        root.discardEditor()
        root.startEdit(entries[0])
        const original = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        loadEditor(entries[0], "secret", original)
        compare(totp.text, original)
        totp.text = ""
        click(child("saveEntryButton"))
        compare(savedEntries, [
            changed("GitHub", { "path": "/Work/GitHub", "group": "Work" }, { "totp": "" })
        ])
        compare(savedSnapshots[savedSnapshots.length - 1], "snapshot /Work/GitHub")
    }

    function test_escape_inside_editor_field_returns_to_list_with_draft() {
        click(child("addEntryButton"))
        const title = child("entryTitleField")
        title.text = "Preserve me"
        tryVerify(() => title.activeFocus, 3000, "a new entry starts in its title")
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
        verify(root.editorDraftAvailable)
        click(child("addEntryButton"))
        compare(title.text, "Preserve me")
    }

    function test_add_after_edit_cancel_is_always_a_fresh_entry() {
        root.startEdit(entries[0])
        loadEditor(entries[0], "old-secret")
        click(child("laterButton"))
        compare(root.view, "list")
        click(child("addEntryButton"))

        const form = child("entryForm")
        compare(root.view, "editor")
        verify(form.creating)
        compare(form.originalPath, "")
        compare(child("entryTitleField").text, "")
        compare(child("entryPasswordField").text, "")
    }

    function test_pending_edit_cannot_leak_into_a_new_entry() {
        root.startEdit(entries[0])
        click(child("laterButton"))
        verify(root.loading)
        const add = child("addEntryButton")
        verify(!add.enabled)

        loadEditor(entries[0], "old-secret")
        verify(!root.loading)
        click(add)
        verify(child("entryForm").creating)
        compare(child("entryTitleField").text, "")
        compare(child("entryPasswordField").text, "")
    }

    function test_root_entry_keeps_an_empty_group_when_editing() {
        const rootEntry = {
            "title": "Root entry",
            "url": "",
            "username": "",
            "group": "",
            "path": "/Root entry",
            "kind": "login",
            "hasPassword": true,
            "hasTotp": false
        }
        root.startEdit(rootEntry)
        loadEditor(rootEntry)
        compare(child("entryGroupField").editText, child("entryForm").rootGroupLabel)
        const save = child("saveEntryButton")
        verify(save.enabled)
        click(save)
        compare(savedEntries, [changed("Root entry", { "path": "/Root entry" }, {})])
    }

    function test_an_entry_in_a_group_named_general_stays_there_when_saved() {
        root.setEntries(entries, ["General", "Personal", "Work"])
        const entry = {
            "title": "Office",
            "url": "",
            "username": "",
            "group": "General",
            "path": "/General/Office",
            "kind": "login",
            "hasPassword": true,
            "hasTotp": false
        }
        root.startEdit(entry)
        loadEditor(entry)
        const combo = child("entryGroupField")
        compare(combo.editText, "General")
        compare(combo.chips.filter(chip => chip.name === "General").length, 1, "the real group has its own chip")
        verify(combo.chips[0].name !== "General", "the ungrouped chip is not the real group")
        child("entryTitleField").text = "Office 2"
        click(child("saveEntryButton"))
        compare(savedEntries, [changed("Office 2", { "path": "/General/Office", "group": "General" }, {})])
    }

    function test_existing_entry_can_move_to_root() {
        root.startEdit(entries[0])
        loadEditor(entries[0])
        child("entryGroupField").editText = child("entryForm").rootGroupLabel
        const save = child("saveEntryButton")
        verify(save.enabled)
        click(save)
        compare(savedEntries, [
            changed("GitHub", { "path": "/Work/GitHub", "group": "" }, {})
        ])
    }

    function test_group_select_is_editable_and_used_for_new_entries() {
        root.setEntries(entries, ["Empty", "Personal", "Work"])
        click(child("addEntryButton"))
        const combo = child("entryGroupField")
        const form = child("entryForm")
        compare(combo.editText, form.rootGroupLabel)
        compare(form.groupOptions, [form.rootGroupLabel, "Empty", "Personal", "Work"])
        compare(form.rootGroupDisplayLabel, qsTranslate("EntryForm", "General"), "the General chip has its own display label")
        compare(combo.chips[0], { "name": form.rootGroupLabel, "label": form.rootGroupDisplayLabel })
        combo.editText = "Personal"
        child("entryTitleField").text = "Selected group"
        child("entryPasswordField").text = "secret"
        click(child("saveEntryButton"))
        compare(savedEntries, [login("Selected group", { "group": "Personal", "password": "secret" })])
    }

    function test_editor_live_validation_prevents_invalid_saves() {
        click(child("addEntryButton"))
        const form = child("entryForm")
        const combo = child("entryGroupField")
        const title = child("entryTitleField")
        const save = child("saveEntryButton")
        title.text = "Unique"
        child("entryPasswordField").text = "secret"
        compare(form.validationError, "")
        verify(save.enabled)
        combo.editText = form.rootGroupLabel
        click(save)
        compare(savedEntries, [login("Unique", { "password": "secret" })])
    }

    function test_editing_an_entry_with_a_twin_accepts_a_new_totp() {
        const mail = {
            "title": "Mail", "url": "", "username": "me", "group": "Work", "path": "/Work/Mail", "kind": "login",
            "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": ""
        }
        const spouse = {
            "title": "Mail", "url": "", "username": "spouse", "group": "Work", "path": "/Work/Mail-personal", "kind": "login",
            "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": ""
        }
        root.setEntries([mail, spouse], ["Work"])
        root.startEdit(mail)
        loadEditor(mail, "secret", "")
        const form = child("entryForm")
        compare(form.validationError, "", "a login of the same site under another username is a different entry")
        verify(child("saveEntryButton").enabled)
        child("entryTotpField").text = "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"
        compare(form.validationError, "")
        click(child("saveEntryButton"))
        compare(savedEntries.length, 1)
        compare(savedEntries[0]["values"], { "totp": "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP" })
    }

    function test_edit_validation_allows_clearing_existing_url() {
        root.startEdit(entries[0])
        loadEditor(entries[0])
        child("entryUrlField").text = ""
        const form = child("entryForm")
        compare(form.validationError, "")
        const save = child("saveEntryButton")
        verify(save.enabled)
        click(save)
        compare(savedSnapshots, ["snapshot /Work/GitHub"])
        compare(savedEntries, [changed("GitHub", { "path": "/Work/GitHub", "group": "Work" }, { "urls": "" })])
    }

    function test_editor_creates_each_kind_with_its_own_fields() {
        root.startAdd()
        const form = child("entryForm")
        const title = child("entryTitleField")
        const username = child("entryUsernameField")
        const totp = child("entryTotpField")
        const addTotp = child("addTotpButton")
        const save = child("saveEntryButton")
        verify(totp.visible)
        verify(!addTotp.visible)

        click(item("entryKindButton:card"))
        compare(form.kind, "card")
        verify(!username.visible)
        verify(!totp.visible)
        verify(addTotp.visible)
        title.text = "Visa"
        const number = child("entryCardNumberField").parent
        verify(!number.shown)
        click(child("entryCardNumberFieldShow"))
        verify(number.shown)
        for (const [name, value] of [["entryCardHolderField", "J DOE"], ["entryCardNumberField", "4111 1111 1111 1111"],
                                     ["entryCardExpiryField", "04/29"], ["entryCardCvvField", "123"], ["entryCardPinField", "0000"],
                                     ["entryUrlField", "bank.example.com"], ["entryNotesField", "Daily card"]]) {
            child(name).text = value
        }
        child("entryFormFlick").reveal(addTotp)
        click(addTotp)
        verify(totp.visible)
        click(save)
        compare(savedEntries, [{
            "originalPath": "", "kind": "card", "group": "", "title": "Visa",
            "values": {
                "notes": "Daily card", "totp": "", "card.holder": "J DOE", "card.number": "4111 1111 1111 1111",
                "card.expiry": "04/29", "card.cvv": "123", "card.pin": "0000", "urls": "bank.example.com"
            },
            "period": 30, "digits": 6, "algorithm": "SHA1"
        }])

        root.discardEditor()
        root.startAdd()
        compare(form.kind, "login")
        compare(findItem("entryKindButton:ssh"), null, "SSH keys cannot be created while they are hidden")
        keyClick(Qt.Key_4, Qt.AltModifier)
        compare(form.kind, "login", "Alt+4 stays the SSH key and does nothing while SSH keys are hidden")
        click(item("entryKindButton:note"))
        title.text = "Wi-Fi"
        child("entryNotesField").text = "ASUS\ncorrect horse"
        click(save)
        compare(savedEntries[savedEntries.length - 1].kind, "note")
        compare(savedEntries[savedEntries.length - 1].values, { "notes": "ASUS\ncorrect horse", "totp": "", "urls": "" })
    }

    function test_a_wifi_network_needs_only_its_name_and_keeps_its_kind_when_edited() {
        root.startAdd()
        settle()
        const form = child("entryForm")
        form.websites = ["cafe.example.com"]
        child("entryTotpField").text = "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"
        keyClick(Qt.Key_5, Qt.AltModifier)
        compare(form.kind, "wifi")
        verify(item("entryKindButton:wifi").selected)
        compare(findItem("entryUrlField"), null, "a Wi-Fi network has no websites")
        verify(!child("entryTotpField").visible)
        verify(!child("addTotpButton").visible, "a Wi-Fi network has no one-time code")
        compare(child("entryUsernameField").Accessible.name, "Network")
        verify(!child("saveEntryButton").enabled)
        compare(item("entrySaveHint").text, "Add the network name to save this Wi-Fi network.", "the disabled Save says why")
        child("entryTitleField").text = "Home"
        verify(!child("saveEntryButton").enabled, "a title alone does not name the network")
        child("entryTitleField").text = ""
        child("entryUsernameField").text = "Home 5G"
        child("entryPasswordField").text = "correct horse"
        compare(child("entryTitleField").placeholderText, "Wi-Fi Home 5G", "the title it gets is shown before saving")
        verify(child("saveEntryButton").enabled)
        click(child("saveEntryButton"))
        compare(savedEntries, [{
            "originalPath": "", "kind": "wifi", "group": "", "title": "Wi-Fi Home 5G",
            "values": { "notes": "", "totp": "", "username": "Home 5G", "password": "correct horse", "urls": "" },
            "period": 30, "digits": 6, "algorithm": "SHA1"
        }])
        root.discardEditor()

        const wifi = { "title": "Wi-Fi Home 5G", "path": "/Wi-Fi Home 5G", "kind": "login", "username": "Home 5G", "url": "androidapp://com.android.settings",
                       "group": "", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "wifi" }
        root.setEntries(entries.concat([wifi]), ["Personal", "Work"])
        root.startEdit(wifi)
        compare(form.kind, "wifi")
        compare(item("entryFormHeading").text, "Edit Wi-Fi network")
        root.setEditorValues("/Wi-Fi Home 5G", { "username": "Home 5G", "password": "correct horse", "urls": "androidapp://com.android.settings", "notes": "", "totp": "" }, "snapshot wifi")
        child("entryPasswordField").text = "battery staple"
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values, { "password": "battery staple" }, "only the change is saved and the entry stays a Wi-Fi network")
        compare(savedEntries[savedEntries.length - 1].kind, "wifi")
        root.discardEditor()

        root.startEdit(wifi)
        root.setEditorValues("/Wi-Fi Home 5G", { "username": "Home 5G", "password": "correct horse", "urls": "androidapp://com.android.settings", "notes": "", "totp": "" }, "snapshot wifi")
        child("entryUsernameField").text = ""
        verify(!child("saveEntryButton").enabled, "an edit cannot take the network name away")
        child("entryUsernameField").text = "Studio "
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].title, "Wi-Fi Studio", "the automatic title follows the renamed network")
        compare(savedEntries[savedEntries.length - 1].values, { "username": "Studio" }, "the name is saved without stray spaces")
        root.discardEditor()

        root.startEdit(withChanges(wifi, { "title": "Router upstairs" }))
        root.setEditorValues("/Wi-Fi Home 5G", { "username": "Home 5G", "password": "correct horse", "urls": "androidapp://com.android.settings", "notes": "", "totp": "" }, "snapshot wifi")
        child("entryUsernameField").text = "Studio"
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].title, "Router upstairs", "a title the user chose stays")
    }

    function test_card_fields_are_shown_masked_and_saved_plain() {
        const form = child("entryForm")
        form.typedValue = (name, text) => text.replace(/\D/g, "")
        form.typedShown = (name, value) => name === "card.expiry" && value.length > 2 ? value.slice(0, 2) + "/" + value.slice(2) : value.replace(/(\d{4})(?=\d)/g, "$1 ")
        root.startAdd()
        click(item("entryKindButton:card"))
        settle()
        child("entryTitleField").text = "Masked"
        const number = child("entryCardNumberField")
        number.forceActiveFocus()
        for (const character of "41111") {
            keyClick(character)
        }
        compare(number.text, "4111 1", "a space appears while typing")
        compare(number.cursorPosition, number.text.length, "the cursor stays at the end")
        const expiry = child("entryCardExpiryField")
        expiry.forceActiveFocus()
        for (const character of "0429") {
            keyClick(character)
        }
        compare(expiry.text, "04/29")
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values["card.number"], "41111")
        compare(savedEntries[savedEntries.length - 1].values["card.expiry"], "0429")
        root.discardEditor()
    }

    function test_a_billing_address_opens_on_demand_and_saves_only_what_changed() {
        root.startAdd()
        click(item("entryKindButton:card"))
        settle()
        const add = child("addBillingButton")
        verify(add.visible)
        verify(!item("entryBilling").visible, "an empty address stays folded away")
        child("entryTitleField").text = "Visa"
        child("entryFormFlick").reveal(add)
        click(add)
        verify(item("entryBilling").visible)
        verify(!add.visible)
        tryVerify(() => child("entryBillingField:card.billing.name").activeFocus, 3000, "the first address field takes the focus")
        compare(child("entryBillingField:card.billing.name").placeholderText, "if not the card holder")
        child("entryBillingField:card.billing.city").text = "Bonn"
        click(child("removeBillingButton"))
        verify(!item("entryBilling").visible, "an address added by mistake folds away again")
        verify(add.visible)
        compare(child("entryBillingField:card.billing.city").text, "", "and nothing of it is saved")
        click(add)
        child("entryBillingField:card.billing.postal").text = "10117"
        child("entryBillingField:card.billing.country").text = "Germany"
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values, { "notes": "", "totp": "", "card.holder": "", "card.number": "", "card.expiry": "", "card.cvv": "", "card.pin": "", "card.billing.postal": "10117", "card.billing.country": "Germany", "urls": "" })
        root.discardEditor()

        const card = kindEntries()[1]
        root.setEntries(entries.concat([card]), ["Personal", "Work"])
        root.startEdit(card)
        root.setEditorValues("/Visa", { "card.holder": "J DOE", "card.number": "4111", "card.expiry": "", "card.cvv": "", "card.pin": "", "card.billing.city": "Berlin", "card.billing.postal": "10117", "urls": "", "notes": "", "totp": "" }, "snapshot /Visa")
        settle()
        verify(item("entryBilling").visible, "a saved address is shown")
        verify(!child("addBillingButton").visible)
        compare(child("entryBillingField:card.billing.city").text, "Berlin")
        verify(!child("entryForm").changed())
        child("entryBillingField:card.billing.postal").text = ""
        child("entryBillingField:card.billing.line1").text = "Unter den Linden 1"
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values, { "card.billing.line1": "Unter den Linden 1", "card.billing.postal": "" })
        root.discardEditor()
        root.startEdit(card)
        root.setEditorValues("/Visa", { "card.holder": "J DOE", "card.number": "4111", "card.expiry": "", "card.cvv": "", "card.pin": "", "card.billing.city": "Berlin", "urls": "", "notes": "", "totp": "" }, "snapshot /Visa")
        settle()
        click(child("removeBillingButton"))
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values, { "card.billing.city": "" }, "removing a saved address clears it")
        root.discardEditor()
        root.startAdd()
        click(item("entryKindButton:card"))
        settle()
        verify(!item("entryBilling").visible, "a new card starts folded again")
        compare(child("entryBillingField:card.billing.city").text, "")
        root.discardEditor()
    }

    function test_a_passkey_is_removed_only_when_saved() {
        root.startEdit(entries[0])
        root.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "https://github.com", "passkey": "github.com  ·  octocat" }, "snapshot")
        settle()
        const form = child("entryForm")
        verify(item("entryPasskey").visible)
        verify(!form.changed())
        click(item("entryPasskeyRemove"))
        verify(form.dropPasskey)
        verify(form.changed(), "a removed passkey is an edit")
        click(item("entryPasskeyRemove"))
        verify(!form.dropPasskey)
        verify(!form.changed())
        click(item("entryPasskeyRemove"))
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].removePasskey, true)
        root.discardEditor()
    }

    function test_editing_keeps_the_kind_and_loads_every_field() {
        const card = kindEntries()[1]
        root.setEntries(entries.concat([card]), ["Personal", "Work"])
        root.startEdit(card)
        const form = child("entryForm")
        compare(form.kind, "card")
        verify(!form.creating)
        verify(!item("entryKindButton:login").visible)
        root.setEditorValues("/Visa", {
            "card.holder": "J DOE", "card.number": "4111", "card.expiry": "04/29", "card.cvv": "", "card.pin": "",
            "urls": "https://bank.example.com", "notes": "", "totp": totpUri
        }, "snapshot /Visa")
        compare(child("entryUrlField").text, "https://bank.example.com")
        verify(child("entryTotpField").visible)
        child("entryCardCvvField").text = "999"
        click(child("saveEntryButton"))
        compare(savedEntries, [{
            "originalPath": "/Visa", "kind": "card", "group": "Personal", "title": "Visa",
            "values": { "card.cvv": "999" },
            "period": 30, "digits": 6, "algorithm": "SHA1"
        }])
        compare(savedSnapshots, ["snapshot /Visa"])
    }

    function test_an_edit_kept_with_escape_resumes_and_discard_asks_twice() {
        const entry = root.currentEntry()
        root.startEdit(entry)
        root.setEditorValues(entry.path, { "username": "octocat", "password": "secret" }, "snapshot")
        child("entryTitleField").text = "GitHub work"
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
        root.startEdit(root.currentEntry())
        compare(child("entryTitleField").text, "GitHub work")
        keyClick(Qt.Key_W, Qt.ControlModifier)
        compare(root.view, "editor")
        keyClick(Qt.Key_W, Qt.ControlModifier)
        compare(root.view, "list")
        compare(root.status, "Draft discarded")
    }

    function test_custom_fields_add_hide_edit_and_remove_with_a_hidden_value() {
        click(child("addEntryButton"))
        settle()
        child("entryTitleField").text = "Bank"
        child("entryCustomNewName").text = "Recovery codes"
        child("entryCustomNewValue").text = "1234 5678"
        child("entryFormFlick").reveal(child("entryCustomAdd"))
        settle()
        click(child("entryCustomAdd"))
        settle()
        verify(child("entryCustomNewName").activeFocus, "the next field starts with its name")
        compare(child("entryForm").customFields.length, 1)
        click(child("entryCustomHidden:0"))
        settle()
        verify(child("entryForm").customFields[0].hidden)
        child("entryCustomValue:0").text = "9999 0000"
        child("entryFormFlick").reveal(child("saveEntryButton"))
        settle()
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries.length, 1)
        compare(savedEntries[0]["values"]["custom.Recovery codes"], "9999 0000")
        compare(savedEntries[0]["protected"], ["custom.Recovery codes"])

        root.mutationFinished("Entry saved")
        settle()
        root.startEdit(entries[0])
        loadEditor(entries[0])
        root.setEditorValues(entries[0].path, { "username": "octocat", "password": "secret", "custom.Note": "one", "custom.Pin": "two" }, "snapshot", ["custom.Pin"])
        settle()
        const form = child("entryForm")
        compare(form.customFields.length, 2)
        compare(form.customFields[1].hidden, true)
        child("entryFormFlick").reveal(child("entryCustomRemove:0"))
        settle()
        click(child("entryCustomRemove:0"))
        settle()
        child("entryFormFlick").reveal(child("saveEntryButton"))
        settle()
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries[savedEntries.length - 1]["values"], { "custom.Note": "" })
        compare(savedEntries[savedEntries.length - 1]["values"]["custom.Pin"], undefined)
    }

    function test_a_change_made_elsewhere_leaves_the_editor_open() {
        open("")
        root.startAdd()
        settle()
        child("entryTitleField").text = "Heron Books"
        root.mutationFinished("Moved to the trash")
        settle()
        compare(root.view, "editor")
        compare(child("entryTitleField").text, "Heron Books")
        child("entryForm").submit()
        root.mutationFinished("Entry saved")
        compare(root.view, "list", "its own save closes it")
    }

    function test_a_custom_field_is_never_lost_silently() {
        root.startAdd()
        const form = child("entryForm")
        child("entryTitleField").text = "Bank"
        verify(!form.customProblem)
        child("entryCustomNewValue").text = "1234 5678"
        verify(!form.canSave, "a value without a name would be thrown away")
        verify(child("entrySaveHint").text.length > 0)
        child("entryCustomNewName").text = "Codes"
        verify(form.canSave)
        form.submit()
        compare(savedEntries[0]["values"]["custom.Codes"], "1234 5678", "a field that was typed but not added is saved too")
        root.mutationFinished("Entry saved")
        settle()

        root.startEdit(entries[0])
        root.setEditorValues(entries[0].path, { "username": "octocat", "custom.Note": "one", "custom.Pin": "two" }, "snapshot", [])
        settle()
        verify(!form.changed())
        child("entryCustomNewName").text = "Pin"
        verify(form.changed(), "leaving asks about a field that was typed but not added")
        verify(!form.canSave, "two fields of one name cannot both be kept")
        child("entryCustomNewName").text = ""
        child("entryCustomName:1").text = "Note"
        verify(!form.canSave)
        child("entryCustomName:1").text = ""
        verify(!form.canSave, "a value whose name was removed is not dropped")
        child("entryCustomName:1").text = "Code"
        verify(form.canSave)
        child("entryCustomNewName").text = "Left"
        child("entryCustomNewValue").text = "behind"
        root.discardEditor()
        root.startAdd()
        compare(child("entryCustomNewName").text, "", "the next entry starts empty")
        compare(child("entryCustomNewValue").text, "")
    }

    function test_the_keyboard_reaches_custom_fields_and_save() {
        root.startAdd()
        child("entryTitleField").text = "Bank"
        child("entryTotpField").forceActiveFocus()
        for (const name of ["entryCustomNewName", "entryCustomNewValue", "saveEntryButton"]) {
            keyClick(Qt.Key_Tab)
            tryVerify(() => child(name).activeFocus, 5000, name)
        }
        child("entryCustomNewValue").forceActiveFocus()
        child("entryCustomNewName").text = "Codes"
        keyClick(Qt.Key_Return, Qt.ControlModifier)
        settle()
        compare(savedEntries.length, 1)
    }

    function test_a_half_loaded_editor_cannot_save() {
        root.startEdit(entries[0])
        root.setEditorValues("/Work/GitLab", {
            "username": "other", "password": "other-secret", "urls": "", "notes": "", "totp": ""
        }, "snap-other", [])
        settle()
        const form = child("entryForm")
        verify(!form.loaded)
        verify(!child("saveEntryButton").enabled)
        child("entryUsernameField").text = "changed"
        click(child("saveEntryButton"))
        form.submit()
        compare(savedEntries, [])
        root.discardEditor()
    }

    function test_a_locked_editor_reloads_current_values_and_saves_only_the_change() {
        const original = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", original)
        const form = child("entryForm")
        child("entryUsernameField").text = "changed"
        root.clearSecrets()
        compare(root.view, "editor")
        verify(form.loaded)
        compare(child("entryPasswordField").text, "secret")
        compare(child("entryTotpField").text, original)
        root.showUnlock()
        let requested = []
        root.editRequested.connect(path => requested.push(path))
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        compare(requested, ["/Work/GitHub"])
        root.setEditorValues("/Work/GitHub", {
            "username": "octocat", "password": "secret", "urls": "https://github.com", "notes": "",
            "totp": original
        }, "snapshot /Work/GitHub", [])
        settle()
        compare(child("entryUsernameField").text, "changed")
        verify(form.changed())
        click(child("saveEntryButton"))
        settle()
        compare(savedEntries, [changed("GitHub", { "path": "/Work/GitHub", "group": "Work" }, { "username": "changed" })])
        compare(savedSnapshots[savedSnapshots.length - 1], "snapshot /Work/GitHub")
        root.discardEditor()
    }

    function test_duplicate_dialog_offers_open_saved_and_keep_editing() {
        root.startEdit(entries[0])
        loadEditor(entries[0])
        root.showDuplicate(entries[0].path, "This entry already exists. Open it from the list to change it.")
        settle()
        verify(root.duplicateOpen)
        root.duplicateOpen = false
        root.showDuplicate(entries[0].path, "This entry already exists.")
        settle()
        root.openDuplicateSaved()
        settle()
        compare(root.view, "details")
        compare(root.currentEntry().path, entries[0].path)
    }

    function test_the_overlay_editor_warns_like_the_main_editor() {
        root.startAdd()
        settle()
        click(item("entryKindButton:card"))
        settle()
        child("entryTitleField").text = "Visa"
        child("entryCardNumberField").text = "12ab34"
        settle()
        verify(item("entryNumberProblem").visible, "the number warning is shown in the overlay too")
        compare(item("entryNumberProblem").text, "Card numbers contain only digits.")
        verify(child("saveEntryButton").enabled, "the warning does not block saving")
        click(child("saveEntryButton"))
        compare(savedEntries[0]["values"]["card.number"], "12ab34")
        root.discardEditor()
    }

    function test_kind_pills_are_reachable_from_the_keyboard() {
        root.startAdd()
        settle()
        const form = child("entryForm")
        tryVerify(() => child("entryTitleField").activeFocus, 3000, "a new entry starts in its title")
        let reached = false
        for (let step = 0; step < 20 && !reached; ++step) {
            keyClick(Qt.Key_Tab)
            wait(0)
            reached = item("entryKindButton:card").activeFocus
        }
        verify(reached, "Tab reaches the kind pills")
        keyClick(Qt.Key_Space)
        settle()
        compare(form.kind, "card")
        root.discardEditor()
    }
}
