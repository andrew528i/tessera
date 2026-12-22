import QtQuick
import QtTest
import "../Theme.js" as ThemeJs

OverlayTestCase {
    name: "OverlayQuickFixes"

    function test_the_quick_window_is_frameless_without_a_border_around_the_panel() {
        open("")
        verify((root.flags & Qt.FramelessWindowHint) !== 0, "the quick window is frameless")
        compare(root.flags & Qt.Dialog, 0, "the quick window is not a dialog the window manager decorates")
        compare(root.color.a, 0, "the window itself is transparent")
        compare(root.visibility, Window.FullScreen)
        const backdrop = child("backdrop")
        compare(backdrop.width, root.width)
        compare(backdrop.height, root.height)
        compare(backdrop.border.width, 0, "the backdrop has no border")
        const panel = child("panel")
        compare(panel.border.width, 1, "the panel keeps only the design's subtle edge")
        const paletteComponent = Qt.createComponent(Qt.resolvedUrl("../TesseraPalette.qml"))
        verify(paletteComponent.status === Component.Ready, paletteComponent.errorString())
        const palette = paletteComponent.createObject(null)
        let backdropColor = ""
        for (const mode of ["dark", "light"]) {
            ThemeJs.state().mode = mode
            wait(0)
            compare(String(panel.color), String(palette.window), "the panel follows the " + mode + " palette")
            compare(String(panel.border.color), String(palette.mid), "the panel edge follows the " + mode + " palette")
            compare(String(backdrop.color), String(palette.backdrop), "the backdrop follows the " + mode + " palette")
            verify(backdropColor !== String(backdrop.color), "the backdrop changes between themes")
            backdropColor = String(backdrop.color)
        }
        palette.destroy()
        ThemeJs.state().mode = "system"
        ThemeJs.state().systemDark = false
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

    function test_a_refused_auto_type_offers_copy_by_button_and_by_keyboard() {
        var accepted = 0
        root.copyOfferAccepted.connect(function() { accepted += 1 })
        root.offerCopy("Auto-Type was not allowed. Copy the value instead.", true)
        settle()
        verify(root.visible, "the overlay comes back to explain what happened")
        compare(root.status, "Auto-Type was not allowed. Copy the value instead.")
        verify(child("copyInsteadButton").visible)
        tryVerify(() => child("copyInsteadButton").activeFocus, 1000, "the offer has the keyboard focus")
        keyClick(Qt.Key_Return)
        compare(accepted, 1)
        keyClick(Qt.Key_C, Qt.ControlModifier)
        compare(accepted, 2)
        click(child("copyInsteadButton"))
        compare(accepted, 3)
        root.copyOffer = false
        verify(!child("copyInsteadButton").visible)
        root.offerCopy("Window changed during Auto-Type. Typing stopped.", false)
        settle()
        verify(!child("copyInsteadButton").visible, "a changed window never offers the value")
        keyClick(Qt.Key_C, Qt.ControlModifier)
        compare(accepted, 3)
    }
}
