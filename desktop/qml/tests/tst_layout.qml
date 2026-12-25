import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayLayout"

    function test_outer_grid_is_consistent_in_every_view() {
        verifyOuterGrid()
        root.showDetails()
        settle()
        verifyOuterGrid()
        root.view = "list"
        root.startAdd()
        settle()
        verifyOuterGrid()
        root.discardEditor()
        root.showGenerated()
        settle()
        verifyOuterGrid()
        click(child("generatorSettingsButton"))
        settle()
        verifyOuterGrid()
        root.view = "list"
        root.showImportExport()
        settle()
        verifyOuterGrid()
        verify(root.panelHeight < root.fixedHeight, "two choices leave no empty strip under them")
        root.view = "list"
        root.showActivity()
        root.setActivity([])
        settle()
        verifyOuterGrid()
        verify(root.panelHeight < root.fixedHeight, "an empty journal leaves no empty strip under it")
    }

    function test_unlock_has_exact_horizontal_and_vertical_rhythm() {
        root.showUnlock()
        settle()
        verifyOuterGrid()
        const panel = child("unlockPanel")
        const button = child("unlockButton")
        compare(panel.x, 0)
        compare(panel.width, root.panelWidth - 32)
        compare(button.x, 0)
        compare(button.width, panel.width)
        compare(button.y, panel.y + panel.height + 10)
        const column = child("mainColumn")
        compare(root.panelHeight - (column.y + button.y + button.height), 16)
    }

    function test_the_locked_quick_window_is_as_narrow_as_its_form() {
        open("")
        const wide = child("panel").width
        const left = root.x
        root.showUnlock()
        settle()
        compare(child("panel").width, 440)
        verify(child("panel").width < wide)
        compare(child("panel").x, (root.width - 440) / 2, "the form is centred")
        compare(root.x, left, "the window does not move, so it stays centred where the desktop cannot move it")
        root.setEntries(entries, ["Personal", "Work"])
        open("")
        compare(child("panel").width, wide, "the unlocked quick window gets its width back")
    }

    function test_a_control_on_a_view_that_goes_away_loses_the_keyboard() {
        root.showDetails()
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 30)
        settle()
        const copy = item("detailsCopyButton:password")
        copy.forceActiveFocus()
        verify(copy.activeFocus)
        const copied = copiedValues.length
        root.view = "list"
        settle()
        verify(!copy.activeFocus, "the hidden copy button gives the keyboard up")
        verify(root.activeFocusItem && root.activeFocusItem.visible, "the keyboard is on something visible: " + root.activeFocusItem)
        keyClick(Qt.Key_Space)
        settle()
        compare(copiedValues.length, copied, "Space does not copy from the hidden details")
    }

    function test_typing_keeps_the_window_height_and_only_the_list_size_sets_it() {
        open("")
        const listHeight = root.panelHeight
        for (const query of ["o", "oct", "octocat", "zzzz", ""]) {
            open(query)
            compare(root.panelHeight, listHeight, "typing \"" + query + "\" does not resize the window")
        }
        root.setEntries([].concat(...Array(12).fill(entries)), ["Personal", "Work"])
        open("")
        const manyHeight = root.panelHeight
        verify(manyHeight > listHeight, "a longer list gets a taller window: " + manyHeight + " > " + listHeight)
        verify(manyHeight <= root.fixedHeight, manyHeight + " <= " + root.fixedHeight)
        open("octocat")
        compare(root.panelHeight, manyHeight, "and keeps it while searching")
    }

    function test_the_panel_grows_downwards_from_a_fixed_top() {
        const top = root.y
        open("")
        const small = root.panelHeight
        root.setEntries([].concat(...Array(12).fill(entries)), ["Personal", "Work"])
        open("")
        const large = root.panelHeight
        verify(large > small, large + " > " + small)
        compare(root.width, root.panelWidth)
        compare(root.y, top)
        root.showGenerated()
        click(child("generatorSettingsButton"))
        settle()
        compare(root.y, top)
        compare(child("panel").height, root.panelHeight)
        verify(root.y + root.height <= Screen.virtualY + root.screenHeight, "the window stays on the screen")
    }

    function test_a_dialog_taller_than_the_panel_grows_the_window_instead_of_being_cut() {
        root.showUnlock()
        settle()
        const listHeight = root.panelHeight
        root.showDuplicate("/Work/GitHub", "")
        tryVerify(() => root.dialogHeight > 0, 2000, "the dialog opens")
        settle()
        verify(root.dialogHeight + 2 * 16 > listHeight, root.dialogHeight + " is taller than the unlock panel " + listHeight)
        compare(root.panelHeight, Math.ceil(root.dialogHeight + 2 * 16))
        root.duplicateOpen = false
        settle()
        compare(root.panelHeight, listHeight)
    }

    function test_rows_keep_equal_side_margins_when_the_list_scrolls() {
        const many = []
        for (let index = 0; index < 30; ++index) {
            const number = String(index).padStart(2, "0")
            many.push(withChanges(entries[0], { "title": "Entry " + number, "path": "/Work/Entry " + number }))
        }
        root.setEntries(many, ["Work"])
        open("")
        const entryList = child("entryList")
        const column = child("mainColumn")
        verify(entryList.contentHeight > entryList.height, entryList.contentHeight + " > " + entryList.height)
        const row = entryList.itemAtIndex(0)
        const left = column.x + entryList.x + row.x
        const right = root.panelWidth - (left + row.width)
        compare(left, 8)
        compare(right, 8)
        const icon = findChild(row, "entryIcon")
        compare(icon.mapToItem(column, 0, 0).x, 0, "the row icon starts on the search field's left edge")
        const search = child("overlaySearch")
        compare(search.mapToItem(column, 0, 0).x, 0)
    }

    function test_every_quick_dialog_sits_inside_the_panel_with_its_scrim() {
        open("")
        root.showDuplicate("/Work/GitHub", "This entry already exists.")
        const duplicate = findChild(root, "duplicateDialog") || child("duplicateDialog")
        verifyDialogInPanel(duplicate)
        root.duplicateOpen = false
        tryVerify(() => !duplicate.visible, 2000)

        root.showGroupDelete("Work", 2)
        const groupDelete = findChild(root, "groupDeleteDialog")
        verifyDialogInPanel(groupDelete)
        groupDelete.close()
        tryVerify(() => !groupDelete.visible, 2000)

        const wifi = withChanges(entries[0], { "title": "Wi-Fi Home 5G", "path": "/Wi-Fi Home 5G", "username": "Home 5G", "tags": "wifi" })
        root.wifiNetwork = (title, username) => username
        root.wifiCode = (network, password) => "1010\n0101\n1010\n0101"
        root.setEntries(entries.concat([wifi]), ["Personal", "Work"])
        open("wi-fi home")
        root.showDetails()
        root.setDetails("/Wi-Fi Home 5G", [field("username", "Network", "Home 5G"), field("password", "Password", "correct horse", true)], [], "", 0)
        settle()
        click(item("detailsShareNetwork"))
        const share = findChild(child("entryDetails"), "shareNetworkDialog")
        verifyDialogInPanel(share)
        share.close()
        tryVerify(() => !share.visible, 2000)

        root.setEntries(entries, ["Personal", "Work"])
        open("")
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", "otpauth://totp/Google:old%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google")
        root.setEditorTotp("/Work/GitHub", "otpauth://totp/Google:new%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google", true, "old@example.com", "new@example.com", "Google")
        settle()
        const replace = findChild(child("entryForm"), "totpReplaceDialog")
        verifyDialogInPanel(replace)
        replace.reject()
        tryVerify(() => !replace.visible, 2000)

        findChild(child("entryForm"), "previewLinkDialog").show({ "open": true, "target": "https://tours.example.com", "shown": "tours.example.com" })
        const link = findChild(child("entryForm"), "previewLinkDialog")
        verifyDialogInPanel(link)
        link.close()
        tryVerify(() => !link.visible, 2000)

        root.trashDraftOpen = true
        const trash = child("overlayTrashDraftDialog")
        verifyDialogInPanel(trash)
        root.trashDraftOpen = false
    }
}
