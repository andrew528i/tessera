import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayActivity"

    function named(name) {
        return child(name)
    }

    function test_activity_shows_imports_and_exports_and_undoes_an_import() {
        root.showActivity()
        settle()
        compare(root.view, "activity")
        compare(activityRequests, [true])
        const view = child("activity")
        root.setActivity([
            { "id": "act1", "action": "import", "time": 1797456561000, "device": "Phone", "format": "keepass-xml", "outcome": "312 added, 4 duplicates, 2 renamed, 3 skipped", "placement": "group:KeePassXC", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null },
            { "id": "act2", "action": "export", "time": 1797456600000, "device": "Laptop", "format": "tessera backup", "outcome": "3 entries exported", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }
        ])
        compare(view.items.length, 2)
        verify(named("undoActivity:act1") !== null)
        compare(named("undoActivity:act2").visible, false, "exports have no undo")

        click(named("undoActivity:act1"))
        compare(undoPreviewRequests, ["act1"])
        root.setUndoPreview({ "entries": 312, "edited": 5, "undone": false })
        verify(named("undoConfirmText").text.includes("312 entries will move to the trash"))
        verify(named("undoConfirmText").text.includes("5 of them were edited after the import"))
        verify(named("undoConfirmText").text.includes("30 days"))
        click(named("undoConfirm"))
        compare(undoImportRequests, ["act1"])

        root.setActivity([
            { "id": "act1", "action": "import", "time": 1797456561000, "device": "Phone", "format": "keepass-xml", "outcome": "312 added, 4 duplicates, 2 renamed, 3 skipped", "placement": "group:KeePassXC", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": 1797456700000 },
            { "id": "act2", "action": "export", "time": 1797456600000, "device": "Laptop", "format": "tessera backup", "outcome": "3 entries exported", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }
        ])
        compare(named("undoActivity:act1").visible, false, "an undone import shows no undo button")
        verify(named("undoneActivity:act1").visible)
        verify(named("undoneActivity:act1").text === "Undone")
        view.forceActiveFocus()
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
    }

    function test_undo_confirmation_can_be_cancelled_and_already_undone_imports_do_nothing() {
        root.showActivity()
        const view = child("activity")
        root.setActivity([{ "id": "act1", "action": "import", "time": 1797456561000, "device": "Phone", "format": "kdbx", "outcome": "1 added", "placement": "folders", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }])
        click(named("undoActivity:act1"))
        root.setUndoPreview({ "entries": 1, "edited": 0, "undone": false })
        verify(named("undoConfirmText").text.includes("1 entry will move to the trash"))
        verify(!named("undoConfirmText").text.includes("group"), "no group line when the import created none")
        root.setUndoPreview({ "entries": 3, "edited": 0, "groups": ["KeePassXC"], "undone": false })
        compare(named("undoConfirmText").text, "3 entries will move to the trash. They can be restored for 30 days. The group KeePassXC that the import created will be removed, restoring its entries brings it back.")
        root.setUndoPreview({ "entries": 2, "edited": 0, "groups": ["Work", "Home"], "undone": false })
        verify(named("undoConfirmText").text.endsWith("The groups Work, Home that the import created will be removed, restoring their entries brings them back."), named("undoConfirmText").text)
        click(named("undoCancel"))
        compare(undoImportRequests, [])
        verify(!view.confirming)

        view.requestUndo("act1")
        root.setUndoPreview({ "entries": 0, "edited": 0, "undone": true })
        verify(named("undoConfirmText").text.includes("already undone"))
        verify(!named("undoConfirm").enabled)
        named("undoCancel").clicked()
        verify(!view.confirming)
        view.forceActiveFocus()
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
    }

    function test_dates_follow_the_chosen_language() {
        root.showActivity()
        const view = child("activity")
        view.dateLocale = Qt.locale("ru_RU")
        const russian = view.whenText(1797456561000)
        verify(/дек/.test(russian) && /2026/.test(russian), "Russian date format: " + russian)
        verify(!/\d{2} \d{2} \d{4}/.test(russian), "no bare numeric date: " + russian)
        view.dateLocale = Qt.locale("de_DE")
        const german = view.whenText(1797456561000)
        verify(/Dez/.test(german) && /:/.test(german), "German date format: " + german)
    }

    function test_device_is_shown_only_when_it_is_another_device() {
        root.showActivity()
        const view = child("activity")
        view.currentDevice = "Phone"
        root.setActivity([
            { "id": "act-inbox", "action": "inbox", "time": 1797456700000, "device": "Phone", "format": "", "outcome": "Saved \"Mail\"", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null },
            { "id": "act-import", "action": "import", "time": 1797456600000, "device": "Laptop", "format": "keepass-xml", "outcome": "1 added, 0 replaced, 0 copied, 0 updated, 0 skipped, 0 copies skipped, 0 left in recycle bin", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }
        ])
        verify(!named("activityDevice:act-inbox").visible, "this device is not repeated")
        verify(named("activityDevice:act-import").visible)
        compare(named("activityDevice:act-import").text, "Laptop")
        compare(named("activityAction:act-import").text, "Import")
        compare(named("activityAction:act-inbox").text, "Saved while locked")
    }

    function test_the_journal_shows_locked_saves_and_plain_words() {
        root.showActivity()
        const view = child("activity")
        root.setActivity([
            { "id": "act3", "action": "inbox", "time": 1797456700000, "device": "Phone", "format": "", "outcome": "Saved \"Mail\"", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null },
            { "id": "act4", "action": "import", "time": 1797456600000, "device": "Laptop", "format": "keepass-xml", "outcome": "1 added, 1 replaced, 0 copied, 0 updated, 2 skipped, 1 copies skipped, 1 left in recycle bin", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }
        ])
        const labels = descendants(root.contentItem).map(item => item.text || "")
        verify(labels.includes("Saved while locked"))
        verify(labels.includes("Import"))
        verify(labels.includes("Saved “Mail” to Tessera"))
        verify(labels.includes("1 entry added · 1 entry updated · 2 skipped by you · 1 duplicate skipped · 1 left in the recycle bin"))
        verify(named("undoActivity:act3") !== null, "locked saves can be undone")
        root.setActivity([{ "id": "act5", "action": "import", "time": 1797456600000, "device": "Laptop", "format": "keepass-xml", "outcome": "0 added, 0 replaced, 0 copied, 0 updated, 0 skipped, 2 copies skipped, 0 left in recycle bin", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }])
        verify(descendants(root.contentItem).map(item => item.text || "").includes("2 duplicates skipped"))
        root.setActivity([{ "id": "act3", "action": "inbox", "time": 1797456700000, "device": "Phone", "format": "", "outcome": "Saved \"Mail\"", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }])
        click(named("undoActivity:act3"))
        root.setUndoPreview({ "entries": 0, "edited": 0, "restored": 0, "undone": false })
        verify(named("undoConfirmText").text.includes("already has this password"))
        verify(!named("undoConfirm").enabled)
        root.setUndoPreview({ "entries": 0, "edited": 0, "restored": 1, "undone": false })
        verify(named("undoConfirmText").text.includes("previous version"))
        verify(named("undoConfirm").enabled)
        click(named("undoConfirm"))
        compare(undoImportRequests, ["act3"])
        view.requestUndo("act3")
        root.setUndoPreview({ "entries": 1, "edited": 0, "restored": 0, "undone": false })
        verify(named("undoConfirmText").text.includes("move to the trash"))
        view.forceActiveFocus()
        keyClick(Qt.Key_Escape)
    }
    function test_empty_journal_offers_to_import_a_file() {
        root.showActivity()
        root.setActivity([])
        settle()
        const button = child("journalEmptyImport")
        verify(button !== null && button.visible)
        click(button)
        compare(root.view, "importExport")
    }

}
