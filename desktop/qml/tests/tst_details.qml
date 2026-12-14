import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayDetails"

    function test_details_secrets_and_totp_refresh() {
        root.showDetails()
        compare(detailRequests, [["/Work/GitHub", true, false]])
        const details = child("entryDetails")
        verify(!details.fieldsLoaded)
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        compare(details.totpCode, "123456")
        verify(!details.loading)
        compare(detailsText("username"), "octocat")
        compare(detailsText("password"), "••••••••••")

        click(item("detailsShowButton:password"))
        compare(detailsText("password"), "secret")
        details.totpPeriod = 1
        details.expiresAt = now() - 1
        root.copyDetailsTotp()
        compare(detailRequests[detailRequests.length - 1], ["/Work/GitHub", true, true])
        compare(details.totpCode, "")
        compare(copiedValues, [])
        root.setDetailsTotp("/Work/GitHub", "654321", now() + 30)
        compare(details.totpCode, "654321")
        compare(detailsText("password"), "secret")
        root.clearDetailsSecrets()
        compare(details.fields, [])
        compare(details.totpCode, "")
    }

    function test_details_copy_buttons() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        click(child("detailsTitleCopyButton"))
        click(item("detailsCopyButton:username"))
        click(item("detailsCopyButton:website:1"))
        click(item("detailsCopyButton:password"))
        click(child("detailsTotpCopyButton"))
        compare(copiedValues, [
            ["GitHub", "Title copied for 15 seconds."],
            ["octocat", "Username copied for 15 seconds."],
            ["https://github.com", "Website copied for 15 seconds."],
            ["secret", "Password copied for 15 seconds."],
            ["123456", "Code copied for 15 seconds."]
        ])
        compare(copyMetadata.map(([, sensitive]) => sensitive), [false, false, false, true, true])
        verify(copyMetadata[copyMetadata.length - 1][0] > now())
    }

    function test_details_show_any_fields_and_copy_the_main_secret() {
        const [note, card] = kindEntries()
        root.setEntries(entries.concat([note, withChanges(card, { "ending": "•••• •••• •••• 1111" })]), ["Personal", "Work"])
        open("visa")
        compare(findChild(child("entryList").itemAtIndex(0), "entrySubtitle").text, "•••• •••• •••• 1111", "a card is told apart by its ending")
        root.showDetails()
        verify(child("entryDetails").visible)
        verify(!child("detailsEditButton").enabled)
        const fields = [
            field("card.holder", "Card holder", "J DOE"),
            withChanges(field("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" }),
            withChanges(field("card.expiry", "Expiry", "0429"), { "shown": "04/29", "masked": "••••••••••" }),
            withChanges(field("card.cvv", "CVV", "123", true), { "shown": "123", "masked": "•••" }),
            field("notes", "Notes", "line one\nline two", false, true),
            field("custom.Bank phone", "Bank phone", "+1 555")
        ]
        root.setDetails("/Visa", fields, [{ "name": "card.png", "size": "5 B" }], "", 0)
        settle()
        verify(child("detailsEditButton").enabled)
        compare(detailsText("card.holder"), "J DOE")
        compare(detailsText("card.number"), "•••• •••• •••• 1111")
        compare(detailsText("card.expiry"), "04/29")
        compare(detailsText("card.cvv"), "•••")
        click(item("detailsShowButton:card.number"))
        compare(detailsText("card.number"), "4111 1111 1111 1111")
        compare(detailsText("notes"), "line one\nline two")
        compare(detailsText("custom.Bank phone"), "+1 555")
        compare(item("detailsFile:card.png").text, "card.png  ·  5 B")
        verify(!item("detailsShowButton:card.holder").visible)
        const modifiers = Qt.ControlModifier | Qt.AltModifier
        keyClick(Qt.Key_C, modifiers)
        click(item("detailsCopyButton:custom.Bank phone"))
        compare(copiedValues, [
            ["4111111111111111", "Card number copied for 15 seconds."],
            ["+1 555", "Bank phone copied for 15 seconds."]
        ])
        compare(copyMetadata.map(([, sensitive]) => sensitive), [true, false])

        root.detailsAction()
        open("wi-fi")
        root.showDetails()
        root.setDetails("/Wi-Fi", [field("notes", "Notes", "router: ASUS", false, true)], [], "123456", now() + 30)
        settle()
        keyClick(Qt.Key_C, modifiers)
        compare(copiedValues[copiedValues.length - 1], ["router: ASUS", "Notes copied for 15 seconds."])
        compare(copyMetadata[copyMetadata.length - 1][1], false)
    }

    function test_details_copy_counts_as_a_use() {
        root.setTargetContext("GitLab", "firefox", "firefox")
        root.openOverlay("mail")
        root.showDetails()
        root.setDetails("/Personal/Mail", [field("password", "Password", "secret", true)], [], "", 0)
        settle()
        click(item("detailsCopyButton:password"))
        root.hide()
        root.setTargetContext("Terminal", "foot", "foot")
        root.openOverlay("")
        compare(root.currentEntry().path, "/Personal/Mail")
    }

    function test_entry_delete_requires_confirmation() {
        root.showDetails()
        const details = child("entryDetails")
        click(child("detailsDeleteButton"))
        verify(details.confirmDelete)
        click(child("cancelDeleteEntryButton"))
        verify(!details.confirmDelete)
        compare(deletedEntries, [])
        click(child("detailsDeleteButton"))
        click(child("confirmDeleteEntryButton"))
        compare(deletedEntries, ["/Work/GitHub"])
    }

    function test_details_delete_is_confirmed_with_enter_and_escape_backs_out() {
        root.showDetails()
        settle()
        const details = child("entryDetails")
        keyClick(Qt.Key_Delete)
        verify(details.confirmDelete)
        keyClick(Qt.Key_Escape)
        verify(!details.confirmDelete)
        compare(root.view, "details")
        keyClick(Qt.Key_Delete)
        keyClick(Qt.Key_Return)
        compare(deletedEntries, ["/Work/GitHub"])
    }

    function test_every_website_has_its_own_open_button() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            field("website:2", "Website", "https://gist.github.com"),
            field("website:3", "Website", "androidapp://com.github.android")
        ]), [], "123456", now() + 30)
        settle()
        click(item("detailsWebsiteOpenButton:website:2"))
        compare(openedUrls, ["https://gist.github.com"])
        verify(item("detailsWebsiteOpenButton:website:1").visible)
        verify(!item("detailsWebsiteOpenButton:website:3").visible, "an app link cannot be opened in a browser")
        click(item("detailsCopyButton:website:3"))
        compare(copiedValues, [["androidapp://com.github.android", "Website copied for 15 seconds."]])
    }

    function test_details_buttons() {
        root.showDetails()
        click(child("detailsOpenButton"))
        compare(openedUrls, ["https://github.com"])
        click(child("detailsBackButton"))
        compare(root.view, "list")
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        click(child("detailsEditButton"))
        compare(root.view, "editor")
        verify(root.loading)
    }
}
