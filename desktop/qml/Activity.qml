import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: activity
    property bool busy: false
    property bool embedded: false
    property var dateLocale: Qt.locale()
    property var items: []
    property string pendingId: ""
    property string pendingAction: ""
    property bool confirming: false
    property var undoPreview: ({})
    spacing: 8

    signal closeRequested()
    signal activityRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)

    TesseraPalette { id: palette }

    function reset() {
        items = []
        pendingId = ""
        pendingAction = ""
        confirming = false
        undoPreview = ({})
    }

    function setItems(list) {
        items = list || []
        confirming = false
        pendingId = ""
        pendingAction = ""
        undoPreview = ({})
    }

    function setUndoPreview(preview) {
        undoPreview = preview
        confirming = true
    }

    function requestUndo(id) {
        pendingId = id
        const item = items.find(current => current.id === id)
        pendingAction = item ? item.action : ""
        undoPreview = ({})
        undoPreviewRequested(id)
    }

    function confirmUndo() {
        if (!busy && pendingId && !undoPreview.undone && (undoPreview.entries > 0 || undoPreview.restored > 0)) {
            const id = pendingId
            undoImportRequested(id)
        }
    }

    function cancelUndo() {
        pendingId = ""
        pendingAction = ""
        confirming = false
        undoPreview = ({})
    }

    function whenText(time) {
        return new Date(time).toLocaleString(activity.dateLocale, Locale.ShortFormat)
    }

    function actionText(item) {
        return item.action === "export" ? qsTr("Export") : item.action === "inbox" ? qsTr("Saved while locked") : qsTr("Import")
    }

    function outcomeText(item) {
        const outcome = item.outcome || ""
        if (item.action === "inbox") {
            let match = /^Saved "(.*)"$/.exec(outcome)
            if (match) {
                return qsTr("Saved “%1” to Tessera").arg(match[1])
            }
            match = /^Updated the password of "(.*)"$/.exec(outcome)
            if (match) {
                return qsTr("Updated the password of “%1”").arg(match[1])
            }
            match = /^Added the login to "(.*)"$/.exec(outcome)
            if (match) {
                return qsTr("Added the login to “%1”").arg(match[1])
            }
            match = /^"(.*)" already has this password$/.exec(outcome)
            if (match) {
                return qsTr("“%1” already has this password").arg(match[1])
            }
            return outcome
        }
        if (item.action === "export") {
            const first = outcome.trim().split(/\s+/)[0]
            return /^\d+$/.test(first) ? qsTr("Exported entries: %1").arg(parseInt(first, 10)) : outcome
        }
        const counts = ({})
        for (const part of outcome.split(",")) {
            const match = /^(\d+)\s+(.+)$/.exec(part.trim())
            if (match) {
                counts[match[2]] = parseInt(match[1], 10)
            }
        }
        const parts = []
        if ((counts["added"] || 0) > 0) {
            parts.push(counts["added"] === 1 ? qsTr("1 entry added") : qsTr("%1 entries added").arg(counts["added"]))
        }
        if ((counts["replaced"] || 0) > 0) {
            parts.push(qsTr("replaced %1").arg(counts["replaced"]))
        }
        if ((counts["copied"] || 0) > 0) {
            parts.push(qsTr("copied %1").arg(counts["copied"]))
        }
        if ((counts["updated"] || 0) > 0) {
            parts.push(qsTr("updated %1").arg(counts["updated"]))
        }
        if ((counts["skipped"] || 0) > 0) {
            parts.push(qsTr("%1 skipped by you").arg(counts["skipped"]))
        }
        if (counts["copies skipped"] === 1) {
            parts.push(qsTr("1 duplicate skipped"))
        } else if ((counts["copies skipped"] || 0) > 1) {
            parts.push(qsTr("%1 duplicates skipped").arg(counts["copies skipped"]))
        }
        if ((counts["left in recycle bin"] || 0) > 0) {
            parts.push(qsTr("%1 left in the recycle bin").arg(counts["left in recycle bin"]))
        }
        return parts.length > 0 ? parts.join(" · ") : qsTr("The file holds nothing new")
    }

    function confirmText() {
        if (activity.undoPreview.undone) {
            return activity.pendingAction === "inbox" ? qsTr("Nothing will change: the login already has this password") : qsTr("This import is already undone")
        }
        if (activity.pendingAction === "inbox") {
            if (activity.undoPreview.entries > 0) {
                return qsTr("The login will move to the trash. It can be restored for 30 days")
            }
            if (activity.undoPreview.restored > 0) {
                return qsTr("The login will go back to its previous version")
            }
            return qsTr("Nothing will change: the login already has this password")
        }
        return (activity.undoPreview.entries > 0
            ? (activity.undoPreview.entries === 1 ? qsTr("1 entry will move to the trash") : qsTr("%1 entries will move to the trash").arg(activity.undoPreview.entries))
            : qsTr("Nothing from this import is left to undo"))
            + (activity.undoPreview.entries > 0 && activity.undoPreview.edited > 0 ? ", " + qsTr("%1 of them were edited after the import").arg(activity.undoPreview.edited) : "")
            + (activity.undoPreview.entries > 0 ? qsTr(". They can be restored for 30 days.") : "")
            + (activity.undoPreview.entries === 0 && activity.undoPreview.restored > 0 ? qsTr("%1 replaced entries will go back to their previous version").arg(activity.undoPreview.restored) : "")
    }

    focus: true

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: qsTr("Journal")
            color: palette.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "activityBack"
            visible: !activity.embedded
            text: "←"
            Layout.preferredWidth: 40
            enabled: !activity.busy
            onClicked: activity.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
        }
    }

    Label {
        visible: activity.items.length === 0
        text: qsTr("Nothing here yet")
        color: palette.placeholderText
        font.pixelSize: 12
    }

    Rectangle {
        visible: activity.items.length > 0
        Layout.fillWidth: true
        implicitHeight: entriesColumn.implicitHeight
        radius: 8
        color: palette.base
        border.width: 1
        border.color: palette.mid
        clip: true

        ColumnLayout {
            id: entriesColumn
            width: parent.width
            spacing: 0

            Repeater {
                model: activity.items
                delegate: ColumnLayout {
                    id: activityRow
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    spacing: 0

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.topMargin: 10
                        Layout.bottomMargin: 8
                        spacing: 3
                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                text: activity.whenText(activityRow.modelData.time)
                                color: palette.windowText
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                            }
                            Item { Layout.fillWidth: true }
                            Label {
                                text: activityRow.modelData.undone !== null && activityRow.modelData.undone !== undefined ? qsTr("Undone") : ""
                                color: palette.placeholderText
                                font.pixelSize: 11
                            }
                        }
                        Label {
                            text: activity.actionText(activityRow.modelData) + " · " + (activityRow.modelData.device || qsTr("unknown device"))
                            color: palette.windowText
                            font.pixelSize: 12
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            text: activity.outcomeText(activityRow.modelData)
                            color: palette.placeholderText
                            font.pixelSize: 11
                        }
                        OverlayButton {
                            objectName: "undoActivity:" + activityRow.modelData.id
                            visible: (activityRow.modelData.action === "import" || activityRow.modelData.action === "inbox") && (activityRow.modelData.undone === null || activityRow.modelData.undone === undefined)
                            text: qsTr("Undo")
                            enabled: !activity.busy
                            onClicked: activity.requestUndo(activityRow.modelData.id)
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.preferredHeight: 1
                        color: palette.mid
                        visible: activityRow.index < activity.items.length - 1
                    }
                }
            }
        }
    }

    Rectangle {
        visible: activity.confirming
        Layout.fillWidth: true
        implicitHeight: confirmColumn.implicitHeight + 16
        radius: 8
        color: palette.base
        border.width: 1
        border.color: palette.highlight

        ColumnLayout {
            id: confirmColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 8
            spacing: 6
            Label {
                objectName: "undoConfirmText"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.windowText
                font.pixelSize: 12
                text: activity.confirmText()
            }
            RowLayout {
                OverlayButton {
                    objectName: "undoCancel"
                    text: qsTr("Cancel")
                    enabled: !activity.busy
                    onClicked: activity.cancelUndo()
                }
                OverlayButton {
                    objectName: "undoConfirm"
                    text: qsTr("Undo")
                    enabled: !activity.busy && !activity.undoPreview.undone && (activity.undoPreview.entries > 0 || activity.undoPreview.restored > 0)
                    onClicked: activity.confirmUndo()
                }
            }
        }
    }
}
