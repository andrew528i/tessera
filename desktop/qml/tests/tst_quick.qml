import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayQuickFixes"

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
        verify(child("addEntryButton").icon.source.toString().endsWith("plus.svg"))
        verify(child("moreButton").icon.source.toString().endsWith("more.svg"))
        verify(child("lockButton").icon.source.toString().endsWith("lock.svg"))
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
        root.holdFocus = true
        root.focusLost()
        compare(closeRequests, [])
        root.holdFocus = false
        root.loading = true
        root.focusLost()
        compare(closeRequests, [])
        root.loading = false
        root.helpVisible = true
        root.focusLost()
        compare(closeRequests, [])
        root.helpVisible = false
        root.focusLost()
        compare(closeRequests, [true])
    }

    function test_the_backdrop_closes_the_launcher_but_the_panel_does_not() {
        root.openOverlay("")
        settle()
        root.hadFocus = true
        click(child("panelClick"))
        compare(closeRequests, [])
        clickAt(child("backdrop"), 8, 8)
        compare(closeRequests, [true])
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
}
