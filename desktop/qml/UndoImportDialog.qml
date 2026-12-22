import QtQuick

AppDialog {
    id: dialog
    property string action: "import"
    property var preview: ({})
    property bool busy: false
    readonly property int entries: preview.entries || 0
    readonly property int edited: preview.edited || 0
    readonly property int restored: preview.restored || 0
    readonly property var groups: preview.groups || []
    readonly property bool undone: preview.undone === true
    readonly property bool canUndo: !undone && (entries > 0 || restored > 0)

    function undoneText() {
        return action === "inbox" ? qsTr("This save is already undone") : qsTr("This import is already undone")
    }

    function inboxText() {
        if (entries > 0) {
            return qsTr("The login will move to the trash. It can be restored for 30 days.")
        }
        if (restored > 0) {
            return qsTr("The login will go back to its previous version.")
        }
        return qsTr("Nothing will change: the login already has this password.")
    }

    function importText() {
        const parts = []
        if (entries > 0) {
            parts.push(entries === 1 ? qsTr("1 entry will move to the trash. It can be restored for 30 days.") : qsTr("%1 entries will move to the trash. They can be restored for 30 days.").arg(entries))
            if (edited > 0) {
                parts.push(entries === 1 ? qsTr("It was edited after the import.") : edited === 1 ? qsTr("1 of them was edited after the import.") : qsTr("%1 of them were edited after the import.").arg(edited))
            }
        }
        if (restored > 0) {
            parts.push(restored === 1 ? qsTr("1 entry will go back to its previous version.") : qsTr("%1 entries will go back to their previous version.").arg(restored))
        }
        if (groups.length === 1) {
            parts.push(qsTr("The group %1 that the import created will be removed, restoring its entries brings it back.").arg(groups[0]))
        } else if (groups.length > 1) {
            parts.push(qsTr("The groups %1 that the import created will be removed, restoring their entries brings them back.").arg(groups.join(", ")))
        }
        return parts.length > 0 ? parts.join(" ") : qsTr("Nothing from this import is left to undo.")
    }

    title: action === "inbox" ? qsTr("Undo this save?") : qsTr("Undo this import?")
    message: undone ? undoneText() : action === "inbox" ? inboxText() : importText()
    rejectText: qsTr("Cancel")
    acceptEnabled: !busy && canUndo
    acceptHint: busy ? "" : undone ? undoneText() : qsTr("Nothing will change")
}
