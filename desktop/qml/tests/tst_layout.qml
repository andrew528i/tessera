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
        compare(root.panelHeight - (column.y + button.y + button.height), 14)
    }

    function test_height_follows_result_count() {
        open("octocat")
        const oneResultHeight = root.panelHeight
        open("")
        const severalResultsHeight = root.panelHeight
        verify(oneResultHeight < severalResultsHeight, oneResultHeight + " < " + severalResultsHeight)
        root.setEntries([].concat(...Array(12).fill(entries)), ["Personal", "Work"])
        open("")
        const manyResultsHeight = root.panelHeight
        verify(manyResultsHeight > severalResultsHeight, manyResultsHeight + " > " + severalResultsHeight)
        verify(manyResultsHeight <= root.fixedHeight, manyResultsHeight + " <= " + root.fixedHeight)
        compare(root.width, root.screenWidth)
        compare(root.height, root.screenHeight)
    }

    function test_the_fullscreen_backdrop_holds_the_panel_while_it_grows() {
        const windowWidth = root.width
        const windowHeight = root.height
        open("octocat")
        const small = root.panelHeight
        open("")
        const large = root.panelHeight
        verify(large > small, large + " > " + small)
        compare(root.width, windowWidth)
        compare(root.height, windowHeight)
        const backdrop = child("backdrop")
        verify(backdrop !== null)
        compare(backdrop.width, root.width)
        compare(backdrop.height, root.height)
        const panel = child("panel")
        compare(panel.x + panel.width / 2, root.width / 2)
    }

    function test_panel_stays_anchored_during_resize_and_reopen() {
        const preferredY = root.preferredY
        compare(child("panel").y, preferredY)
        root.showGenerated()
        compare(child("panel").y, preferredY)
        click(child("generatorSettingsButton"))
        compare(child("panel").y, preferredY)
        settle()
        compare(child("panel").y, preferredY)
        root.openOverlay("")
        compare(child("panel").y, preferredY)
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
        compare(left, 16)
        compare(right, 16)
    }
}
