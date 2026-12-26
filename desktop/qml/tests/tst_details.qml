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
        compare(item("detailsTotpCode").text, "··· ···", "an expired code is never shown")
        compare(copiedValues, [])
        root.setDetailsTotp("/Work/GitHub", "654321", now() + 30)
        compare(details.totpCode, "654321")
        wait(0)
        compare(copiedValues.map(copied => copied[0]), ["654321"], "a code asked for between two codes is copied as soon as it is there")
        details.expiresAt = now() - 1
        details.updateRemaining()
        click(item("detailsTotpCopyButton"))
        compare(copiedValues.length, 1)
        root.setDetailsTotp("/Work/GitHub", "111222", now() + 30)
        root.setDetailsTotp("/Work/GitHub", "111222", now() + 30)
        wait(0)
        compare(copiedValues.map(copied => copied[0]), ["654321", "111222"], "also with the button, and only once")
        compare(detailsText("password"), "secret")
        root.clearDetailsSecrets()
        compare(details.fields, [])
        compare(details.totpCode, "")
    }

    function test_the_one_time_code_is_ready_when_the_details_appear() {
        root.showDetails()
        settle()
        const details = child("entryDetails")
        verify(child("detailsTotp").visible, "the code block is reserved while details load")
        verify(child("detailsTotp").height > 0, "the reserved code block has its height")
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        compare(details.totpCode, "123456")
        verify(!details.loading)
        verify(!details.fieldsLoaded || details.fields.length > 0)
    }

    function test_details_copy_buttons() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        verify(child("detailsTitleCopyButton") === null, "the title has no separate copy button")
        click(item("detailsCopyButton:username"))
        click(item("detailsCopyButton:website:1"))
        click(item("detailsCopyButton:password"))
        click(child("detailsTotpCopyButton"))
        compare(copiedValues, [
            ["octocat", "Username copied"],
            ["https://github.com", "Website copied"],
            ["secret", "Password copied. The clipboard clears in 15 seconds."],
            ["123456", "Code copied. The clipboard clears in 15 seconds."]
        ])
        compare(copyMetadata.map(([, sensitive]) => sensitive), [false, false, true, true])
        verify(copyMetadata[copyMetadata.length - 1][0] > now())
        child("entryDetails").clipboardSeconds = 60
        click(item("detailsCopyButton:password"))
        compare(copiedValues[copiedValues.length - 1], ["secret", "Password copied. The clipboard clears in 60 seconds."], "the message follows the setting")
    }

    function test_a_card_copies_what_is_tapped_and_turns_over() {
        const [, visa] = kindEntries()
        root.setEntries(entries.concat([visa]), ["Personal", "Work"])
        open("visa")
        root.showDetails()
        root.setDetails("/Visa", [
            field("card.holder", "Card holder", "J Doe"),
            withChanges(field("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" }),
            withChanges(field("card.expiry", "Expiry", "0429"), { "shown": "04/29", "masked": "••••••••••" }),
            withChanges(field("card.cvv", "CVV", "123", true), { "shown": "123", "masked": "•••" }),
            withChanges(field("card.pin", "PIN", "4321", true), { "shown": "4321", "masked": "••••" }),
            field("notes", "Notes", "Travel card", false, true)
        ], [], "", 0)
        settle()
        const card = child("detailsCard")
        verify(card.visible)
        compare(findChild(card, "cardValue:card.number").text, "•••• •••• •••• 1111")
        compare(findChild(card, "cardValue:card.holder").text, "J DOE")
        compare(findChild(card, "cardValue:card.expiry").text, "04/29")
        compare(detailsText("notes"), "Travel card", "the other fields stay under the card")
        verify(!item("detailsCardFields").visible, "the card details wait on the second page")
        compare(findItem("detailsField:card.number", item("detailsBody")), null, "card values are not listed twice")
        mouseClick(findChild(card, "cardValue:card.number"))
        compare(copiedValues[copiedValues.length - 1], ["4111111111111111", "Card number copied. The clipboard clears in 15 seconds."])
        click(item("detailsCopyCvv"))
        compare(copiedValues[copiedValues.length - 1], ["123", "CVV copied. The clipboard clears in 15 seconds."])
        click(item("detailsCopyPin"))
        compare(copiedValues[copiedValues.length - 1], ["4321", "PIN copied. The clipboard clears in 15 seconds."])
        mouseClick(findChild(card, "cardReveal"))
        compare(findChild(card, "cardValue:card.number").text, "4111 1111 1111 1111")
        verify(!card.back)
        click(item("detailsCardTurn"))
        verify(card.back)
        compare(findChild(card, "cardValue:card.cvv").text, "•••", "revealing the number keeps the CVV hidden")
        findChild(card, "cardRevealBack").clicked()
        compare(findChild(card, "cardValue:card.cvv").text, "123")
        click(item("detailsCardTurn"))
        compare(findChild(card, "cardValue:card.number").text, "4111 1111 1111 1111")
        findChild(card, "cardReveal").clicked()
        compare(findChild(card, "cardValue:card.number").text, "•••• •••• •••• 1111", "hiding the number leaves the back as it is")
        verify(card.backShown)
        click(item("detailsFieldsView"))
        settle()
        tryVerify(() => !card.visible, 2000, "the card slides away")
        verify(item("detailsCardFields").visible)
        compare(detailsText("card.number"), "•••• •••• •••• 1111")
        compare(findItem("detailsField:card.number", item("detailsBody")), null, "the card details stay out of the list below")
        compare(detailsText("notes"), "Travel card", "the other fields stay under the card details")
        verify(item("detailsCardView").Accessible.checkable, "the view tabs are toggles")
        verify(!item("detailsCardTurn").Accessible.checkable, "an action pill is not a toggle")
        const details = child("entryDetails")
        card.numberShown = true
        details.entry = Object.assign({}, details.entry)
        settle()
        verify(card.numberShown && !details.cardView, "a refresh of the list leaves the open entry as it is")
        details.fieldsLoaded = false
        details.fieldsLoaded = true
        settle()
        verify(!card.back && !card.numberShown && !card.backShown, "an entry that is opened again hides the revealed card")
    }

    function test_a_billing_address_is_its_own_section_in_both_card_views() {
        const [, visa] = kindEntries()
        root.setEntries(entries.concat([visa]), ["Personal", "Work"])
        open("visa")
        root.showDetails()
        root.setDetails("/Visa", [
            field("card.holder", "Card holder", "J Doe"),
            withChanges(field("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" }),
            field("card.billing.line1", "Address line 1", "Unter den Linden 1"),
            field("card.billing.postal", "Postal code", "10117"),
            field("notes", "Notes", "Travel card", false, true)
        ], [], "", 0)
        settle()
        const billing = item("detailsBilling")
        verify(billing.visible, "the address shows under the card")
        compare(detailsText("card.billing.postal"), "10117")
        verify(findChild(billing, "detailsValue:card.billing.line1") !== null, "the address rows sit in their own section")
        click(item("detailsCopyButton:card.billing.postal"))
        compare(copiedValues[copiedValues.length - 1], ["10117", "Postal code copied"])
        click(item("detailsFieldsView"))
        settle()
        verify(billing.visible)
        compare(descendants(billing).filter(child => child.objectName === "detailsValue:card.billing.postal").length, 1, "listed once in the details view too")
        compare(findChild(billing, "detailsValue:card.holder"), null)
        compare(findChild(item("detailsCardFields"), "detailsValue:card.billing.postal"), null, "the details page keeps to the card itself")
        root.setDetails("/Visa", [field("card.holder", "Card holder", "J Doe"), withChanges(field("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" })], [], "", 0)
        settle()
        verify(!billing.visible, "a card without an address has no empty section")
    }

    function test_a_card_switches_between_its_face_and_its_details_by_keys_drag_and_wheel() {
        const [, visa] = kindEntries()
        root.setEntries(entries.concat([visa]), ["Personal", "Work"])
        open("visa")
        root.showDetails()
        root.setDetails("/Visa", [
            field("card.holder", "Card holder", "J DOE"),
            field("card.number", "Card number", "4111111111111111", true),
            field("card.expiry", "Expiry", "04/29"),
            field("card.cvv", "CVV", "123", true),
            field("card.pin", "PIN", "4321", true),
            field("notes", "Notes", "Travel card", false, true)
        ], [], "", 0)
        settle()
        const details = child("entryDetails")
        const pages = item("detailsCardPages")
        const height = pages.height
        const panel = item("detailsCardFields")
        const rows = descendants(panel).filter(current => current.objectName.startsWith("detailsField:")).sort((left, right) => left.index - right.index)
        compare(rows.map(row => row.objectName.slice(13)), ["card.holder", "card.number", "card.expiry", "card.cvv", "card.pin"], "the card details hold every card value, in order")

        details.forceActiveFocus()
        keyClick(Qt.Key_Right)
        tryVerify(() => !details.cardView, 2000, "Right works as soon as the details are open, no pill needs focus")
        keyClick(Qt.Key_Left)
        tryVerify(() => details.cardView, 2000)
        verify(root.helpModel("details").some(row => row.label === "Card or details"), "the keyboard help lists it")
        item("detailsCardView").forceActiveFocus()
        keyClick(Qt.Key_Right)
        tryVerify(() => !child("detailsCard").visible, 2000, "Right shows the details")
        verify(!details.cardView)
        verify(item("detailsFieldsView").activeFocus, "the focus follows the selected tab")
        compare(pages.height, height, "switching does not move what is below")
        keyClick(Qt.Key_Left)
        tryVerify(() => !panel.visible, 2000, "Left shows the card again")
        verify(details.cardView && item("detailsCardView").activeFocus)

        mouseDrag(pages, pages.width * 0.8, pages.height / 2, -pages.width * 0.7, 0)
        tryVerify(() => !details.cardView && pages.offset === 1 && !child("detailsCard").visible, 2000, "a swipe to the left shows the details")
        mouseDrag(pages, pages.width * 0.2, pages.height / 2, pages.width * 0.7, 0)
        tryVerify(() => details.cardView && pages.offset === 0 && !panel.visible, 2000, "a swipe to the right shows the card")

        mouseWheel(pages, pages.width / 2, pages.height / 2, 0, -240)
        wait(300)
        verify(details.cardView, "scrolling up or down leaves the card where it is")
        mouseWheel(pages, pages.width / 2, pages.height / 2, -240, 0)
        tryVerify(() => !details.cardView && !pages.moving, 2000, "a sideways scroll shows the details")
        compare(pages.offset, 1, "the details slide fully into place")
        mouseDrag(pages, pages.width * 0.5, pages.height / 2, pages.width * 0.1, 0)
        tryVerify(() => !pages.moving, 2000)
        verify(!details.cardView && pages.offset === 1, "a short drag springs back")
        compare(copiedValues, [], "switching copies nothing")
    }

    function test_a_wifi_network_is_shared_with_a_code() {
        const wifi = { "title": "Wi-Fi Home 5G", "path": "/Wi-Fi Home 5G", "kind": "login", "username": "Home 5G", "url": "androidapp://com.android.settings",
                       "group": "", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "wifi" }
        const codes = []
        root.wifiNetwork = (title, username) => username
        root.wifiCode = (network, password) => {
            codes.push([network, password])
            return "1010\n0101\n1010\n0101"
        }
        root.setEntries(entries.concat([wifi]), ["Personal", "Work"])
        open("wi-fi home")
        root.showDetails()
        compare(child("entryDetails").entry.path, "/Wi-Fi Home 5G")
        root.setDetails("/Wi-Fi Home 5G", [field("username", "Network", "Home 5G"), field("password", "Password", "correct horse", true)], [], "", 0)
        settle()
        compare(codes, [], "the code is made only when asked for")
        verify(item("detailsShareNetwork").visible)
        click(item("detailsShareNetwork"))
        const dialog = findChild(child("entryDetails"), "shareNetworkDialog")
        tryVerify(() => dialog.opened, 2000, "Share network opens the code")
        compare(codes, [["Home 5G", "correct horse"]])
        compare(findChild(dialog.contentItem, "shareNetworkName").text, "Home 5G")
        const code = findChild(dialog.contentItem, "shareNetworkCode")
        verify(code.visible && code.width === code.height && code.width > 100, "a square code big enough to scan")
        compare(code.Accessible.name, "QR code for Home 5G")
        verify(root.panelHeight >= dialog.implicitHeight, "the quick window grows to hold the whole dialog")
        compare(copiedValues, [], "sharing copies nothing")
        keyClick(Qt.Key_Escape)
        tryVerify(() => !dialog.visible, 2000, "Escape closes it")
        compare(dialog.code, "", "the code with the password is not kept after closing")
        click(item("detailsShareNetwork"))
        tryVerify(() => dialog.opened, 2000)
        root.clearDetailsSecrets()
        tryVerify(() => !dialog.visible, 2000, "locking or hiding the quick window takes the code away")
        compare(dialog.code, "")
        root.setDetails("/Wi-Fi Home 5G", [field("username", "Network", "Home 5G"), field("password", "Password", "correct horse", true)], [], "", 0)
        settle()

        root.setDetails("/Wi-Fi Home 5G", [field("password", "Password", "correct horse", true)], [], "", 0)
        root.wifiNetwork = (title, username) => ""
        settle()
        verify(!item("detailsShareNetwork").visible, "a network without a name cannot be shared")
    }

    function test_the_countdown_is_read_once_and_an_expired_code_says_it_refreshes() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        verify(item("totpSeconds").Accessible.ignored, "the seconds are not read twice")
        compare(item("detailsTotpCode").Accessible.name, "123 456")
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() - 1)
        settle()
        compare(item("detailsTotpCode").Accessible.name, "Refreshing the code")
    }

    function test_a_failed_details_load_shows_an_error_with_retry() {
        root.showDetails()
        root.setDetailsError("/Work/GitHub", "The Tessera daemon is not running")
        settle()
        verify(child("detailsLoadError").visible, "the overlay details show the error")
        compare(child("detailsLoadError").text, "The Tessera daemon is not running")
        verify(child("detailsPanelRetryButton").visible)
        detailRequests = []
        click(child("detailsPanelRetryButton"))
        compare(detailRequests, [["/Work/GitHub", true, false]])
    }

    function test_a_passkey_folds_its_details_and_exports_with_the_master_password() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("passkey", "Passkey", "github.com  ·  octocat"), { "passkeyRow": true, "credential": "AAEC", "site": "github.com" }),
            withChanges(field("passkey.name", "Username", "octocat"), { "passkeyDetail": true, "credential": "AAEC" }),
            withChanges(field("passkey.id", "Key ID", "AAEC"), { "passkeyDetail": true, "credential": "AAEC" }),
            withChanges(field("passkey.actions", "", ""), { "passkeyDetail": true, "passkeyActions": true, "credential": "AAEC", "passkeyLabel": "", "site": "github.com", "added": "24 Dec 2026" })
        ]), [], "", 0)
        settle()
        compare(detailsText("passkey"), "github.com  ·  octocat")
        verify(!item("detailsField:passkey.id").visible, "the details stay folded")
        verify(!item("detailsField:passkey.actions").visible, "the actions stay folded with the key")
        click(item("detailsPasskeyMore"))
        settle()
        compare(detailsText("passkey.id"), "AAEC")
        tryVerify(() => item("detailsPasskeyExport").visible)
        item("detailsPasskeyExport").clicked()
        tryVerify(() => item("passkeyExportPanel").visible)
        verify(!item("passkeyExportConfirm").enabled, "no export without the master password")
        item("passkeyExportPassword").text = "correct horse battery"
        verify(item("passkeyExportConfirm").enabled)
        child("entryDetails").finishPasskeyExport("file:///home/me/My%20Shop.passkey")
        compare(passkeyExports, [["/Work/GitHub", "AAEC", "correct horse battery", "/home/me/My Shop.passkey"]])
        tryVerify(() => !item("passkeyExportPanel").visible)
        compare(item("passkeyExportPassword").text, "", "the password is not kept")
    }

    function test_enter_presses_the_focused_control_and_types_nothing() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("passkey", "Passkey", "github.com  ·  octocat"), { "passkeyRow": true, "credential": "AAEC", "site": "github.com" }),
            withChanges(field("passkey.actions", "", ""), { "passkeyDetail": true, "passkeyActions": true, "credential": "AAEC", "passkeyLabel": "", "site": "github.com", "added": "24 Dec 2026" })
        ]), [], "", 0)
        settle()
        click(item("detailsPasskeyMore"))
        tryVerify(() => item("detailsPasskeyName").visible)
        item("detailsPasskeyName").clicked()
        tryVerify(() => item("passkeyNameField").activeFocus)
        item("passkeyNameField").text = "Laptop"
        keyClick(Qt.Key_Return)
        compare(selectedValues, [], "no password is typed into another window")
        compare(passkeyNames, [["/Work/GitHub", "AAEC", "Laptop"]])
        item("detailsHistoryButton").forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(selectedValues, [])
        compare(root.view, "history")
        keyClick(Qt.Key_Escape)
        compare(root.view, "details")
        settle()
        child("entryDetails").forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(selectedValues, [["/Work/GitHub", "password", "type"]], "Enter still types the password when no control has the keyboard")
    }

    function test_each_passkey_folds_on_its_own_and_is_named_or_removed_alone() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("passkey", "Passkey", "github.com  ·  octocat"), { "passkeyRow": true, "credential": "AAEC", "site": "github.com" }),
            withChanges(field("passkey.id", "Key ID", "AAEC"), { "passkeyDetail": true, "credential": "AAEC" }),
            withChanges(field("passkey.actions", "", ""), { "passkeyDetail": true, "passkeyActions": true, "credential": "AAEC", "passkeyLabel": "", "site": "github.com", "added": "24 Dec 2026" }),
            withChanges(field("passkey:1", "Laptop", "github.com  ·  octocat"), { "passkeyRow": true, "credential": "AAED", "passkeyLabel": "Laptop", "site": "github.com" }),
            withChanges(field("passkey.id:1", "Key ID", "AAED"), { "passkeyDetail": true, "credential": "AAED" }),
            withChanges(field("passkey.actions:1", "", ""), { "passkeyDetail": true, "passkeyActions": true, "credential": "AAED", "passkeyLabel": "Laptop", "site": "github.com", "added": "24 Dec 2026" })
        ]), [], "", 0)
        settle()
        compare(item("detailsField:passkey:1").label, "Laptop", "a named key shows its name")
        click(item("detailsPasskeyMore:1"))
        settle()
        tryVerify(() => item("detailsField:passkey.id:1").visible)
        verify(!item("detailsField:passkey.id").visible, "only the chosen key unfolds")
        tryVerify(() => item("detailsPasskeyName").visible)
        item("detailsPasskeyName").clicked()
        tryVerify(() => item("passkeyNamePanel").visible)
        compare(item("passkeyNameField").text, "Laptop")
        verify(!item("passkeyNameSave").enabled, "an unchanged name is not saved")
        item("passkeyNameField").text = "  Work laptop "
        item("passkeyNameSave").clicked()
        compare(passkeyNames, [["/Work/GitHub", "AAED", "Work laptop"]])
        tryVerify(() => !item("passkeyNamePanel").visible)
        verify(item("detailsField:passkey.actions:1").visible && !item("detailsField:passkey.actions").visible, "the actions sit inside the opened key only")
        tryVerify(() => item("detailsField:passkey.actions:1").y > 0 && item("detailsField:passkey.actions:1").y === item("detailsField:passkey.id:1").y + item("detailsField:passkey.id:1").height, 3000, "right under its last row")
        verify(item("detailsPasskeyTint:passkey:1").visible, "the opened key is tinted apart from its neighbours")
        item("detailsPasskeyRemove").clicked()
        tryVerify(() => item("passkeyRemovePanel").visible)
        compare(item("passkeyRemoveQuestion").text, "Remove Laptop?", "the question names the key")
        compare(passkeyRemovals, [], "nothing is removed before it is confirmed")
        item("passkeyRemoveConfirm").clicked()
        compare(passkeyRemovals, [["/Work/GitHub", "AAED", "github.com"]])
        tryVerify(() => !item("detailsField:passkey.id:1").visible)
        click(item("detailsPasskeyMore"))
        tryVerify(() => item("detailsPasskeyRemove").visible)
        item("detailsPasskeyRemove").clicked()
        tryVerify(() => item("passkeyRemovePanel").visible)
        compare(item("passkeyRemoveQuestion").text, "Remove the passkey added on 24 Dec 2026?", "a key without a name is named by its day")
        item("passkeyRemoveCancel").clicked()
        tryVerify(() => item("detailsPasskeyRemove").visible)
    }

    function test_passkey_more_reveals_in_place_without_moving_or_rebuilding_rows() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("passkey", "Passkey", "github.com  ·  octocat"), { "passkeyRow": true, "credential": "AAEC", "site": "github.com" }),
            withChanges(field("passkey.name", "Username", "octocat"), { "passkeyDetail": true, "credential": "AAEC" }),
            withChanges(field("passkey.id", "Key ID", "AAEC"), { "passkeyDetail": true, "credential": "AAEC" }),
            field("custom.Recovery", "Recovery", "later")
        ]), [], "", 0)
        settle()
        const panel = child("panel")
        const above = item("detailsField:passkey")
        const hidden = item("detailsField:passkey.id")
        const below = item("detailsField:custom.Recovery")
        const top = () => above.mapToItem(panel, 0, 0).y
        const under = () => below.mapToItem(panel, 0, 0).y
        const windowHeight = root.height
        for (const opening of [true, false]) {
            const frames = []
            const record = () => frames.push({ "panel": panel.height, "above": top(), "below": under() })
            root.frameSwapped.connect(record)
            const start = { "panel": panel.height, "above": top(), "below": under() }
            click(item("detailsPasskeyMore"))
            tryVerify(() => frames.length > 3 && root.revealsMoving === 0, 3000, "the reveal runs over several frames")
            wait(200)
            root.frameSwapped.disconnect(record)
            verify(frames.length > 3, "animated, not a jump: " + frames.length + " frames")
            for (let index = 0; index < frames.length; ++index) {
                const frame = frames[index]
                const before = index > 0 ? frames[index - 1] : start
                compare(frame.above, start.above, "the row above never moves")
                verify(opening ? frame.panel >= before.panel : frame.panel <= before.panel, "the panel height moves one way: " + JSON.stringify(frames))
                verify(opening ? frame.below >= before.below : frame.below <= before.below, "the row below slides one way: " + JSON.stringify(frames))
            }
            compare(root.height, windowHeight, "the window itself is never resized")
            compare(item("detailsField:passkey.id"), hidden, "the rows are the same items, not rebuilt")
            verify(item("detailsField:passkey.id").visible === opening)
        }
    }

    function quickHistory(path) {
        const version = (m, at, differs, changes, fields) => ({ "version": { "m": m, "c": 1, "d": "00" }, "at": at, "differs": differs, "changes": changes, "loaded": fields !== null, "fields": fields || [] })
        const value = (name, label, text, secret = false, differs = false) => ({ "name": name, "label": label, "value": text, "shown": text, "masked": "••••••••••", "secret": secret, "multiline": false, "differs": differs })
        const versions = [version(3000, 2000000000000 - 60000, [], [{ "name": "username", "label": "Username", "kind": "changed" }], [value("username", "Username", "octocat")])]
        versions.push(version(2000, 2000000000000 - 3600000, ["Password"], [{ "name": "password", "label": "Password", "kind": "changed" }, { "name": "notes", "label": "Notes", "kind": "removed" }], null))
        for (let index = 0; index < 8; ++index) {
            versions.push(version(1000 - index, 2000000000000 - 7200000 - index * 60000, ["Password"], [], [value("password", "Password", "old " + index, true, true)]))
        }
        return { "path": path, "versions": versions }
    }

    function test_quick_history_opens_from_details_highlights_changes_copies_and_restores() {
        open("github")
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "", 0)
        settle()
        const history = item("detailsHistoryButton")
        compare(history.shortcut, "Ctrl+H", "the hint shows the real shortcut")
        click(history)
        compare(root.view, "history")
        compare(historyRequests, [["history", "/Work/GitHub"]])
        verify(!child("historyList").visible && !child("historyEmpty").visible, "nothing claims to be empty while it loads")
        const windowHeight = root.height
        root.setHistory(quickHistory("/Work/GitHub"))
        settle()
        compare(child("historyList").count, 10, "ten versions are listed")
        compare(item("versionSummary:1").text, "Changed: Password  ·  Removed: Notes")
        compare(item("versionDiffers:1").text, "Different from now: Password")
        click(item("version:1"))
        compare(historyRequests[1].slice(0, 2), ["version", "/Work/GitHub"], "values load only when a version opens")
        root.setHistoryVersion({ "path": "/Work/GitHub", "version": { "m": 2000, "c": 1, "d": "00" }, "fields": [
            { "name": "username", "label": "Username", "value": "octocat", "shown": "octocat", "masked": "••••••••••", "secret": false, "multiline": false, "differs": false },
            { "name": "password", "label": "Password", "value": "hunter2", "shown": "hunter2", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }
        ] })
        settle()
        const body = item("versionBody:1")
        tryVerify(() => findChild(body, "versionValue:password") !== null && findChild(body, "versionValue:password").visible, 2000)
        compare(findChild(body, "versionValue:password").text, "••••••••••", "secrets stay masked")
        verify(findChild(body, "versionChangeTint:password").visible, "the field changed by that save is tinted")
        verify(!findChild(body, "versionChangeTint:username").visible)
        compare(findChild(body, "versionRemoved:1").text, "Removed: Notes")
        click(findChild(body, "versionShow:password"))
        compare(findChild(body, "versionValue:password").text, "hunter2")
        const copy = findChild(body, "versionCopy:password")
        copy.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(copiedValues[copiedValues.length - 1][0], "hunter2", "a value is copied from the version by keyboard")
        compare(root.height, windowHeight, "the window keeps its size")
        click(findChild(body, "restoreVersion:2000"))
        const confirm = findChild(root, "quickRestoreDialog")
        verifyDialogInPanel(confirm)
        click(findChild(confirm, "restoreVersionAccept"))
        const restore = historyRequests[historyRequests.length - 1]
        compare(restore.slice(0, 3), ["restore", "/Work/GitHub", { "m": 2000, "c": 1, "d": "00" }])
        compare(root.view, "details", "after Restore the details show again")
        click(item("detailsHistoryButton"))
        root.setHistory(quickHistory("/Work/GitHub"))
        settle()
        click(item("version:0"))
        settle()
        keyClick(Qt.Key_Escape)
        compare(root.view, "history", "Escape closes the open version first")
        compare(child("quickHistory").openVersion, "")
        keyClick(Qt.Key_Escape)
        compare(root.view, "details", "then goes back to the details")
    }

    function test_quick_history_without_versions_says_so() {
        open("github")
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "", 0)
        settle()
        root.showHistory()
        root.setHistory({ "path": "/Work/GitLab", "versions": [] })
        verify(!child("historyEmpty").visible, "a reply for another entry is ignored")
        root.setHistory({ "path": "/Work/GitHub", "versions": [] })
        settle()
        verify(child("historyEmpty").visible)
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
        root.setDetails("/Visa", fields, [], "", 0)
        settle()
        verify(child("detailsEditButton").enabled)
        verify(child("detailsCard").visible, "a card opens as a card")
        click(item("detailsFieldsView"))
        settle()
        compare(detailsText("card.holder"), "J DOE")
        compare(detailsText("card.number"), "•••• •••• •••• 1111")
        compare(detailsText("card.expiry"), "04/29")
        compare(detailsText("card.cvv"), "•••")
        const pages = item("detailsCardPages")
        tryVerify(() => !pages.moving && pages.offset === 1, 2000, "the details slide in")
        click(item("detailsShowButton:card.number"))
        compare(detailsText("card.number"), "4111 1111 1111 1111")
        compare(detailsText("notes"), "line one\nline two")
        compare(detailsText("custom.Bank phone"), "+1 555")
        compare(findItem("detailsShowButton:card.holder"), null, "a plain value has no show button")
        const modifiers = Qt.ControlModifier | Qt.AltModifier
        keyClick(Qt.Key_C, modifiers)
        click(item("detailsCopyButton:custom.Bank phone"))
        compare(copiedValues, [
            ["4111111111111111", "Card number copied. The clipboard clears in 15 seconds."],
            ["+1 555", "Bank phone copied"]
        ])
        compare(copyMetadata.map(([, sensitive]) => sensitive), [true, false])

        root.detailsAction()
        open("wi-fi")
        root.showDetails()
        root.setDetails("/Wi-Fi", [field("notes", "Notes", "router: ASUS", false, true)], [], "123456", now() + 30)
        settle()
        keyClick(Qt.Key_C, modifiers)
        compare(copiedValues[copiedValues.length - 1], ["router: ASUS", "Notes copied"])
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

    function test_trash_moves_to_the_editor_and_asks_when_edited() {
        root.showDetails()
        verify(findItem("detailsDeleteButton") === null, "the details view has no Move to trash")
        root.startEdit(entries[0])
        loadEditor(entries[0])
        const trash = item("entryTrashButton")
        verify(trash.visible)
        child("entryTitleField").text = "Changed"
        click(trash)
        settle()
        compare(deletedEntries, [], "nothing is trashed before the answer")
        verify(child("overlayTrashDraftDialog").visible)
        click(child("overlayTrashDraftKeepEditing"))
        settle()
        compare(root.view, "editor")
        compare(child("entryTitleField").text, "Changed")
        click(trash)
        settle()
        click(child("overlayTrashDraftAccept"))
        settle()
        compare(deletedEntries, ["/Work/GitHub"])
        compare(root.view, "list")
    }

    function test_the_details_open_in_window_action() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        const button = item("detailsOpenWindowButton")
        compare(button.text, "Open in window")
        verify(button.visible)
        click(button)
        compare(openInMainRequests, ["/Work/GitHub"])
        keyClick(Qt.Key_O, Qt.ControlModifier | Qt.ShiftModifier)
        compare(openInMainRequests, ["/Work/GitHub", "/Work/GitHub"])
    }

    function test_delete_key_moves_the_entry_to_trash_and_escape_closes_details() {
        root.showDetails()
        settle()
        keyClick(Qt.Key_Delete)
        compare(deletedEntries, ["/Work/GitHub"])
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
    }

    function test_every_website_has_its_own_open_button() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            field("website:2", "Website", "https://gist.github.com"),
            withChanges(field("website:3", "App", "Slack"), {
                "secondary": "com.github.android", "app": "com.github.android", "copy": "androidapp://com.github.android"
            })
        ]), [], "123456", now() + 30)
        settle()
        click(item("detailsWebsiteOpenButton:website:2"))
        compare(openedUrls, ["https://gist.github.com"])
        verify(item("detailsWebsiteOpenButton:website:1").visible)
        verify(findItem("detailsWebsiteOpenButton:website:3") === null, "an app link cannot be opened in a browser")
        compare(detailsText("website:3"), "Slack")
        compare(item("detailsSecondary:website:3").text, "com.github.android")
        verify(findItem("detailsCopyButton:website:3") === null, "app rows have no copy action")
    }

    function test_an_app_row_shows_the_synced_icon_name_and_package() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("website:2", "App", "Slack"), {
                "secondary": "com.slack",
                "app": "com.slack",
                "copy": "androidapp://com.slack",
                "icon": Qt.resolvedUrl("../qr-code.png")
            })
        ]), [], "123456", now() + 30)
        settle()
        compare(item("detailsAppsLabel").text, "Apps")
        compare(item("detailsAppsLabel").font.capitalization, Font.AllUppercase)
        const icon = item("detailsAppIcon:website:2")
        verify(icon.visible, "the app row has an icon tile")
        tryVerify(() => icon.hasImage, 5000, "the synced app icon is drawn")
        compare(detailsText("website:2"), "Slack")
        compare(item("detailsSecondary:website:2").text, "com.slack")
        verify(!item("detailsAppIcon:website:1").visible, "a website row has no app icon")
        verify(!item("detailsSecondary:website:1").visible, "a website row has no secondary line")
        verify(findItem("detailsFieldLabel:website:2") === null, "the app row has no per-row label")
        verify(findItem("detailsCopyButton:website:2") === null, "the app row has no copy action")
        compare(copiedValues, [])
    }

    function test_app_rows_group_under_one_apps_section_without_actions() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields().concat([
            withChanges(field("website:2", "App", "Slack"), {
                "secondary": "com.slack", "app": "com.slack", "copy": "androidapp://com.slack"
            }),
            withChanges(field("website:3", "App", "Viber"), {
                "secondary": "com.viber.voip", "app": "com.viber.voip", "copy": "androidapp://com.viber.voip"
            })
        ]), [], "123456", now() + 30)
        settle()
        compare(item("detailsAppsLabel").text, "Apps")
        compare(item("detailsAppsLabel").font.capitalization, Font.AllUppercase)
        compare(detailsText("website:2"), "Slack")
        compare(item("detailsSecondary:website:2").text, "com.slack")
        compare(detailsText("website:3"), "Viber")
        compare(item("detailsSecondary:website:3").text, "com.viber.voip")
        for (const name of ["website:2", "website:3"]) {
            verify(findItem("detailsFieldLabel:" + name) === null, "app rows have no per-row label")
            verify(findItem("detailsCopyButton:" + name) === null, "app rows have no copy action")
            verify(findItem("detailsShowButton:" + name) === null, "app rows have no reveal action")
            verify(findItem("detailsWebsiteOpenButton:" + name) === null, "app rows have no browser action")
        }
        compare(copiedValues, [])
    }

    function test_details_buttons() {
        root.showDetails()
        verify(child("detailsOpenButton") === null, "websites open from their own link, not a second button")
        click(child("detailsBackButton"))
        compare(root.view, "list")
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        click(child("detailsEditButton"))
        compare(root.view, "editor")
        verify(root.loading)
    }
}
