import QtQuick
import QtTest
import "../Theme.js" as ThemeJs

OverlayTestCase {
    name: "OverlayQuickFixes"

    function test_the_quick_window_is_a_small_floating_tool_window_without_a_backdrop() {
        open("")
        verify((root.flags & Qt.FramelessWindowHint) !== 0, "the quick window is frameless")
        compare(root.flags & Qt.WindowType_Mask, Qt.Tool, "a tool window stays out of the taskbar and the switcher")
        verify((root.flags & Qt.WindowStaysOnTopHint) !== 0, "the quick window floats above other windows")
        compare(root.color.a, 0, "only the rounded panel is drawn")
        compare(root.visibility, Window.Windowed, "never full screen, so nothing dims or covers the desktop")
        compare(root.width, root.panelWidth)
        compare(root.height, root.fixedHeight)
        compare(child("panel").height, root.panelHeight)
        verify(root.panelHeight < root.screenHeight / 2, root.panelHeight + " is a small panel")
        compare([root.minimumWidth, root.maximumWidth], [root.panelWidth, root.panelWidth])
        compare(child("backdrop"), null, "no layer is drawn outside the panel")
        compare(root.x, Screen.virtualX + Math.round((root.screenWidth - root.panelWidth) / 2))
        compare(root.y, Screen.virtualY + root.preferredY)
        const panel = child("panel")
        compare(panel.border.width, 1, "the panel keeps only the design's subtle edge")
        const paletteComponent = Qt.createComponent(Qt.resolvedUrl("../TesseraPalette.qml"))
        verify(paletteComponent.status === Component.Ready, paletteComponent.errorString())
        const palette = paletteComponent.createObject(null)
        for (const mode of ["dark", "light"]) {
            ThemeJs.state().mode = mode
            wait(0)
            compare(String(panel.color), String(palette.window), "the panel follows the " + mode + " palette")
            compare(String(panel.border.color), String(palette.mid), "the panel edge follows the " + mode + " palette")
        }
        palette.destroy()
        ThemeJs.state().mode = "system"
        ThemeJs.state().systemDark = false
        wait(0)
    }

    function test_results_are_a_selectable_list_and_menus_give_the_keyboard_back_to_search() {
        open("")
        compare(child("searchInput").Accessible.name, "Search")
        verify(child("group:").Accessible.checked, "the active filter says so, not only its colour")
        verify(!child("group:Work").Accessible.checked)
        const list = child("entryList")
        compare(list.Accessible.role, Accessible.List)
        const first = list.itemAtIndex(0)
        compare(first.Accessible.role, Accessible.ListItem)
        compare(first.Accessible.name, first.title)
        list.currentIndex = 1
        verify(list.itemAtIndex(1).Accessible.selected, "the highlighted row is selected")
        verify(!first.Accessible.selected)
        click(child("moreButton"))
        const menu = findChild(root, "quickMoreMenu")
        tryVerify(() => menu.opened, 2000, "the menu opens")
        const button = child("moreButton")
        verify(!findChild(button, "buttonHintLoader").active, "the button's hint does not cover its open menu")
        const buttonEnd = button.mapToItem(null, button.width, 0).x
        const menuEnd = () => menu.parent.mapToItem(null, menu.x + menu.width, menu.y + menu.height)
        verify(Math.abs(menuEnd().x - buttonEnd) <= 1, "the menu ends at its button: " + menuEnd().x + " vs " + buttonEnd)
        tryVerify(() => child("panel").height >= menuEnd().y, 2000, "the panel grows so the whole menu is inside it and can be clicked")
        menu.close()
        tryVerify(() => child("searchInput").focus && !child("moreButton").focus, 2000, "typing goes to the search again, not to the menu button")
    }

    function test_tag_words_stay_readable_on_their_tint_in_both_themes() {
        const luminance = color => [color.r, color.g, color.b]
            .map(value => value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4))
            .reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index], 0)
        const contrast = (first, second) => {
            const [light, dark] = [luminance(first), luminance(second)].sort((a, b) => b - a)
            return (light + 0.05) / (dark + 0.05)
        }
        const palette = Qt.createComponent(Qt.resolvedUrl("../TesseraPalette.qml")).createObject(null)
        for (const mode of ["dark", "light"]) {
            ThemeJs.state().mode = mode
            wait(0)
            for (const tag of palette.tagOrder) {
                const tint = Qt.lighter(palette.tagTint(tag), 1)
                for (const background of [palette.window, palette.selection]) {
                    const chip = Qt.rgba(0.16 * tint.r + 0.84 * background.r, 0.16 * tint.g + 0.84 * background.g, 0.16 * tint.b + 0.84 * background.b, 1)
                    verify(contrast(tint, chip) >= 4.5, mode + " " + tag + ": " + contrast(tint, chip).toFixed(2) + ":1 on its chip")
                }
            }
        }
        palette.destroy()
        ThemeJs.state().mode = "system"
        wait(0)
    }

    function test_groups_stay_in_vault_order() {
        root.setEntries(initialEntries(), ["Work", "Personal", "Archive"])
        const labels = root.groupChips.map(chip => chip.label)
        compare(labels[1], "Work  2")
        compare(labels[2], "Personal  1")
        compare(labels[3], "Archive  0")
    }

    function test_a_computer_without_a_vault_offers_to_set_up_tessera() {
        var setups = 0
        root.setupRequested.connect(function() { setups += 1 })
        root.unlockVisible = true
        root.vaultExists = false
        verify(child("noVaultPanel").visible)
        verify(!child("unlockPanel").visible)
        verify(!child("unlockButton").visible)
        click(child("setupTesseraButton"))
        compare(setups, 1)
        settle()
        verifyOuterGrid()
        root.vaultExists = true
        verify(child("unlockPanel").visible)
        verify(!child("noVaultPanel").visible)
    }

    function test_help_and_lock_are_visible_controls() {
        root.openOverlay("")
        settle()
        var locks = 0
        root.lockRequested.connect(function() { locks += 1 })
        verify(child("addEntryButton").visible)
        verify(child("moreButton").visible)
        verify(child("lockButton").visible)
        compare(child("addEntryButton").iconName, "plus")
        compare(child("moreButton").iconName, "more")
        compare(child("lockButton").iconName, "lock")
        compare(child("addEntryButton").Accessible.name, "New entry")
        compare(child("moreButton").Accessible.name, "More actions")
        compare(child("lockButton").Accessible.name, "Lock")
        const generated = findChild(root, "generatedButton")
        const shortcuts = findChild(root, "helpButton")
        verify(generated !== null, "generated passwords live in the menu")
        verify(shortcuts !== null, "shortcuts live in the menu")
        shortcuts.triggered()
        verify(root.helpVisible)
        shortcuts.triggered()
        verify(!root.helpVisible)
        click(child("lockButton"))
        compare(locks, 1)
    }

    function test_losing_focus_hides_the_launcher_unless_typing_or_dialoguing() {
        root.openOverlay("")
        settle()
        root.hadFocus = true
        root.loading = true
        root.focusLost()
        compare(closeRequests, [])
        root.loading = false
        root.focusLost()
        compare(closeRequests, [true])
    }

    function test_the_panel_keeps_its_height_until_the_details_are_there() {
        const many = Array.from({ length: 12 }, (_, index) => withChanges(entries[1], { "path": "/many/" + index, "title": "Entry " + index }))
        root.setEntries(many, ["Work"])
        open("")
        const listHeight = root.shownHeight
        let lowest = listHeight
        let changes = 0
        let previous = listHeight
        root.shownHeightChanged.connect(() => {
            changes += root.shownHeight > previous ? 1 : 0
            previous = root.shownHeight
            lowest = Math.min(lowest, root.shownHeight)
        })
        root.showDetails()
        wait(300)
        compare(root.shownHeight, listHeight, "nothing moves while the entry is read")
        root.setDetails(root.currentEntry().path, [{ "name": "username", "label": "Username", "value": "a@b.example", "protected": false }, { "name": "password", "label": "Password", "value": "", "protected": true }], [], "", 0)
        settle()
        tryVerify(() => root.shownHeight === root.panelHeight)
        verify(root.panelHeight < listHeight)
        compare([lowest, changes], [root.panelHeight, 0], "one change, without a dip")
    }

    function test_the_unlock_prompt_stays_and_help_closes_only_when_another_app_takes_the_focus() {
        root.openOverlay("")
        settle()
        root.unlockVisible = true
        root.hadFocus = true
        root.anotherAppActive = true
        root.focusLost()
        wait(0)
        compare(closeRequests, [], "the owner keeps the unlock prompt open when focus leaves")
        root.unlockVisible = false
        root.helpVisible = true
        root.hadFocus = true
        root.anotherAppActive = false
        root.focusLost()
        wait(0)
        compare(closeRequests, [], "focus moving to Tessera's own tray menu or window keeps the help")
        root.anotherAppActive = true
        root.focusLost()
        tryVerify(() => closeRequests.length === 1, 2000, "a click into another app closes the help")
        root.helpVisible = false
        root.anotherAppActive = Qt.binding(() => Qt.application.state !== Qt.ApplicationActive)
    }

    function test_losing_focus_closes_the_launcher_unless_the_pointer_only_moved_it() {
        root.openOverlay("")
        settle()
        root.hadFocus = true
        root.desktopReportsFocus = true
        root.deactivated()
        compare(closeRequests, [], "with focus following the mouse, leaving the window does not close the launcher")
        root.focusLost()
        compare(closeRequests, [true], "a click on another window, reported by the desktop, closes it")
        root.openOverlay("")
        settle()
        root.hadFocus = true
        root.desktopReportsFocus = false
        root.deactivated()
        compare(closeRequests, [true, true], "with click to focus, any focus loss closes it")
    }

    function test_undo_appears_next_to_the_message_while_a_trash_can_be_undone() {
        root.openOverlay("")
        settle()
        var undos = 0
        root.undoRequested.connect(function() { undos += 1 })
        root.showStatus("Moved to Trash")
        root.undoAvailable = true
        verify(child("undoButton").visible)
        click(child("undoButton"))
        compare(undos, 1)
        root.undoAvailable = false
        verify(!child("undoButton").visible)
    }

    function test_a_refused_auto_type_offers_copy_by_button_and_by_keyboard() {
        var accepted = 0
        var selected = 0
        root.copyOfferAccepted.connect(function() { accepted += 1 })
        root.valueSelected.connect(function() { selected += 1 })
        const refused = "Auto-Type was not allowed. Copy the value instead."
        root.offerCopy(refused, true, true)
        settle()
        verify(root.visible, "the overlay comes back to explain what happened")
        compare(root.status, refused)
        verify(child("copyInsteadButton").visible)
        tryVerify(() => child("copyInsteadButton").activeFocus, 1000, "the offer has the keyboard focus")
        keyClick(Qt.Key_Return)
        compare(accepted, 1)
        compare(root.status, "Copied. The clipboard clears in 15 seconds.", "the copy is confirmed with the real timeout")
        verify(!child("copyInsteadButton").visible, "an offer is used once")

        root.offerCopy(refused, true, true)
        settle()
        keyClick(Qt.Key_C, Qt.ControlModifier)
        compare(accepted, 2)
        root.offerCopy(refused, true, false)
        settle()
        click(child("copyInsteadButton"))
        compare(accepted, 3)
        compare(root.status, "Copied")

        root.view = "details"
        root.offerCopy(refused, true, true)
        settle()
        tryVerify(() => child("copyInsteadButton").activeFocus, 1000)
        keyClick(Qt.Key_Return)
        compare(accepted, 4, "Enter on the offer copies in the details view too")
        compare(selected, 0, "and never starts Auto-Type again")
        root.view = "list"

        root.offerCopy(refused, true, true)
        settle()
        root.showError("The entry could not be saved.")
        verify(!child("copyInsteadButton").visible, "the offer goes away with its message")
        keyClick(Qt.Key_C, Qt.ControlModifier)
        compare(accepted, 4)
        root.offerCopy("The TOTP expired. Auto-Type stopped; nothing was copied.", false, false)
        settle()
        verify(!child("copyInsteadButton").visible, "an expired code is never offered")
        keyClick(Qt.Key_C, Qt.ControlModifier)
        compare(accepted, 4)
    }

    function test_typing_without_the_permission_offers_the_settings_and_copy() {
        var opened = 0
        root.permissionSettingsRequested.connect(function() { opened += 1 })
        root.offerCopy("Tessera needs your permission.", true, true, true)
        settle()
        verify(child("permissionButton").visible && child("copyInsteadButton").visible)
        click(child("permissionButton"))
        compare(opened, 1)
        verify(child("copyInsteadButton").visible, "copying stays possible while the settings are open")
        root.showStatus("Auto-Type is allowed now. Choose the value again.")
        verify(!child("permissionButton").visible)
        root.offerCopy("Window changed.", true, true)
        settle()
        verify(!child("permissionButton").visible)
    }
}
