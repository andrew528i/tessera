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
        compare(panel.width, root.width - 32)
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
        compare(root.height, root.fixedHeight)
    }

    function test_only_the_panel_grows_and_clicks_below_it_pass_through() {
        const windowHeight = root.height
        open("octocat")
        const small = root.panelHeight
        open("")
        const large = root.panelHeight
        verify(large > small, large + " > " + small)
        compare(root.height, windowHeight)
    }

    function test_top_edge_stays_anchored_during_resize_and_reopen() {
        const preferredY = root.preferredY
        compare(root.y, preferredY)
        root.showGenerated()
        compare(root.y, preferredY)
        click(child("generatorSettingsButton"))
        compare(root.y, preferredY)
        settle()
        compare(root.y, preferredY)
        root.y = preferredY + 100
        root.openOverlay("")
        compare(root.y, preferredY)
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
        const right = root.width - (left + row.width)
        compare(left, 16)
        compare(right, 16)
    }
}
