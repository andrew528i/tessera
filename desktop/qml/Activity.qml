import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: activity
    property bool busy: false
    property bool embedded: false
    property var dateLocale: Qt.locale()
    property string currentDevice: ""
    property var items: []
    property string pendingId: ""
    property string pendingAction: ""
    property bool confirming: false
    property var undoPreview: ({})
    property real maxHeight: 100000
    readonly property real contentHeight: embedded ? Math.max(120, height - headerRow.implicitHeight - spacing) : Math.max(120, maxHeight - headerRow.implicitHeight - spacing)
    spacing: theme.spaceL

    signal closeRequested()
    signal activityRequested()
    signal importRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)

    TesseraPalette { id: theme }

    function reset() {
        items = []
        pendingId = ""
        pendingAction = ""
        confirming = false
        undoPreview = ({})
    }

    function setItems(list) {
        items = list || []
        pendingId = ""
        pendingAction = ""
        confirming = false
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
        return new Date(time).toLocaleString(activity.dateLocale, "d MMM yyyy, HH:mm")
    }

    function actionText(item) {
        return item.action === "export" ? qsTr("Export") : item.action === "inbox" ? qsTr("Saved while locked") : qsTr("Import")
    }

    function showDevice(item) {
        return activity.currentDevice.length > 0 && item.device && item.device.length > 0 && item.device !== activity.currentDevice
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
        const added = counts["added"] || 0
        const changed = (counts["replaced"] || 0) + (counts["updated"] || 0)
        const copies = counts["copied"] || 0
        const skipped = counts["skipped"] || 0
        const duplicates = counts["copies skipped"] || 0
        const recycle = counts["left in recycle bin"] || 0
        const parts = []
        if (added > 0) {
            parts.push(added === 1 ? qsTr("1 entry added") : qsTr("%1 entries added").arg(added))
        }
        if (changed > 0) {
            parts.push(changed === 1 ? qsTr("1 entry updated") : qsTr("%1 entries updated").arg(changed))
        }
        if (copies > 0) {
            parts.push(copies === 1 ? qsTr("1 copy added") : qsTr("%1 copies added").arg(copies))
        }
        if (skipped > 0) {
            parts.push(qsTr("%1 skipped by you").arg(skipped))
        }
        if (duplicates > 0) {
            parts.push(duplicates === 1 ? qsTr("1 duplicate skipped") : qsTr("%1 duplicates skipped").arg(duplicates))
        }
        if (recycle > 0) {
            parts.push(recycle === 1 ? qsTr("1 left in the recycle bin") : qsTr("%1 entries left in the recycle bin").arg(recycle))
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
        const text = (activity.undoPreview.entries > 0
            ? (activity.undoPreview.entries === 1 ? qsTr("1 entry will move to the trash") : qsTr("%1 entries will move to the trash").arg(activity.undoPreview.entries))
            : qsTr("Nothing from this import is left to undo"))
            + (activity.undoPreview.entries > 0 && activity.undoPreview.edited > 0 ? ", " + qsTr("%1 of them were edited after the import").arg(activity.undoPreview.edited) : "")
            + (activity.undoPreview.entries > 0 ? qsTr(". They can be restored for 30 days.") : "")
            + (activity.undoPreview.entries === 0 && activity.undoPreview.restored > 0 ? qsTr("%1 replaced entries will go back to their previous version").arg(activity.undoPreview.restored) : "")
        const groups = activity.undoPreview.groups || []
        if (groups.length === 0) {
            return text
        }
        const removed = groups.length === 1
            ? qsTr("The group %1 that the import created will be removed, restoring its entries brings it back.").arg(groups[0])
            : qsTr("The groups %1 that the import created will be removed, restoring their entries brings them back.").arg(groups.join(", "))
        return text + (text.endsWith(".") ? " " : ". ") + removed
    }

    focus: true

    RowLayout {
        id: headerRow
        Layout.fillWidth: true
        spacing: theme.spaceM
        OverlayButton {
            objectName: "activityBack"
            visible: !activity.embedded
            iconName: "back"
            Layout.preferredWidth: 40
            enabled: !activity.busy
            onClicked: activity.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
            Accessible.name: qsTr("Back")
        }
        Label {
            text: qsTr("Journal")
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
    }

    Item {
        Layout.fillWidth: true
        Layout.preferredHeight: activity.contentHeight

        EmptyState {
            anchors.fill: parent
            anchors.topMargin: theme.spaceHuge * 2
            visible: activity.items.length === 0
            titleObjectName: "activityEmptyTitle"
            title: qsTr("Nothing here yet")
            text: qsTr("Imports, exports and saves made while locked appear here.")
            actionText: qsTr("Import from a file…")
            actionObjectName: "journalEmptyImport"
            onActionTriggered: activity.importRequested()
        }

        Rectangle {
            visible: activity.items.length > 0
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: height < parent.height - 48 ? theme.spaceHuge : 0
            height: Math.min(activityList.contentHeight + 2, parent.height)
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.mid
            clip: true

            Flickable {
                id: activityList
                objectName: "activityList"
                anchors.fill: parent
                anchors.margins: 1
                clip: true
                contentWidth: width
                contentHeight: activityColumn.implicitHeight
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: TesseraScrollBar {}

                Column {
                    id: activityColumn
                    width: activityList.width
                    spacing: 0

                    Repeater {
                        model: activity.items

                        Item {
                            id: activityRow
                            required property var modelData
                            required property int index
                            width: activityColumn.width
                            implicitHeight: rowColumn.implicitHeight
                            height: implicitHeight

                            ColumnLayout {
                                id: rowColumn
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.leftMargin: theme.spaceXxl
                                anchors.rightMargin: theme.spaceXl
                                spacing: theme.spaceXxs

                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.topMargin: theme.spaceL
                                    spacing: theme.spaceM
                                    Label {
                                        objectName: "activityAction:" + activityRow.modelData.id
                                        Layout.fillWidth: true
                                        text: activity.actionText(activityRow.modelData)
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        objectName: "activityTime:" + activityRow.modelData.id
                                        Layout.alignment: Qt.AlignVCenter
                                        text: activity.whenText(activityRow.modelData.time)
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontCaption
                                    }
                                }
                                Label {
                                    objectName: "activityDevice:" + activityRow.modelData.id
                                    visible: activity.showDevice(activityRow.modelData)
                                    Layout.fillWidth: true
                                    text: activityRow.modelData.device || ""
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontCaption
                                    elide: Text.ElideRight
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    text: activity.outcomeText(activityRow.modelData)
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontSmall
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.bottomMargin: theme.spaceM
                                    spacing: theme.spaceM
                                    OverlayButton {
                                        objectName: "undoActivity:" + activityRow.modelData.id
                                        visible: (activityRow.modelData.action === "import" || activityRow.modelData.action === "inbox") && (activityRow.modelData.undone === null || activityRow.modelData.undone === undefined)
                                        variant: "quiet"
                                        flush: true
                                        compact: true
                                        alignLeft: true
                                        fontSize: theme.fontSmall
                                        text: qsTr("Undo")
                                        enabled: !activity.busy
                                        onClicked: activity.requestUndo(activityRow.modelData.id)
                                    }
                                    Label {
                                        objectName: "undoneActivity:" + activityRow.modelData.id
                                        visible: activityRow.modelData.undone !== null && activityRow.modelData.undone !== undefined
                                        text: qsTr("Undone")
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontCaption
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 1
                                    color: theme.mid
                                    visible: activityRow.index < activity.items.length - 1
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    AppDialog {
        id: undoDialog
        objectName: "undoDialog"
        visible: activity.confirming
        title: activity.pendingAction === "inbox" ? qsTr("Undo this save?") : qsTr("Undo this import?")
        titleObjectName: "undoDialogTitle"
        message: activity.confirmText()
        messageObjectName: "undoConfirmText"
        acceptText: qsTr("Undo")
        rejectText: qsTr("Cancel")
        acceptEnabled: !activity.busy && !activity.undoPreview.undone && (activity.undoPreview.entries > 0 || activity.undoPreview.restored > 0)
        acceptHint: activity.busy ? "" : activity.undoPreview.undone ? qsTr("This import is already undone") : qsTr("Nothing will change")
        acceptObjectName: "undoConfirm"
        rejectObjectName: "undoCancel"
        onAccepted: activity.confirmUndo()
        onRejected: activity.cancelUndo()
        onClosed: if (activity.confirming) activity.cancelUndo()
    }
}
