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
    property bool loaded: false
    property string error: ""
    property string pendingId: ""
    property string pendingAction: ""
    property string undoingId: ""
    property bool confirming: false
    property var undoPreview: ({})
    property real maxHeight: 100000
    readonly property real errorSpace: errorLine.visible ? errorLine.implicitHeight + theme.spaceM : 0
    readonly property real neededHeight: items.length > 0 ? activityList.contentHeight + 2 + errorSpace : (error.length > 0 ? failedState : emptyState).implicitHeight
    readonly property real contentHeight: embedded ? Math.max(120, height - headerRow.implicitHeight - spacing) : Math.min(neededHeight, Math.max(120, maxHeight - headerRow.implicitHeight - spacing))
    spacing: theme.spaceL

    signal closeRequested()
    signal activityRequested()
    signal importRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)

    TesseraPalette { id: theme }

    function reset() {
        items = []
        loaded = false
        error = ""
        currentDevice = ""
        pendingId = ""
        pendingAction = ""
        undoingId = ""
        confirming = false
        undoPreview = ({})
    }

    function startLoading() {
        loaded = items.length > 0
        error = ""
    }

    function setItems(list, device) {
        items = list || []
        loaded = true
        error = ""
        if (device !== undefined) {
            currentDevice = device || ""
        }
        undoingId = ""
        pendingId = ""
        pendingAction = ""
        confirming = false
        undoPreview = ({})
    }

    function setUndoPreview(id, preview) {
        if (pendingId === "" || id !== pendingId) {
            return false
        }
        undoPreview = preview || ({})
        confirming = true
        return true
    }

    function setFailed(id, message) {
        if (id === "") {
            if (loaded) {
                return false
            }
            loaded = true
            error = message || qsTr("Could not load the journal")
            return true
        }
        if (id !== pendingId && id !== undoingId) {
            return false
        }
        undoingId = ""
        cancelUndo()
        error = message || qsTr("Could not undo the import")
        return true
    }

    function requestUndo(id) {
        pendingId = id
        const item = items.find(current => current.id === id)
        pendingAction = item ? item.action : ""
        undoPreview = ({})
        error = ""
        undoPreviewRequested(id)
    }

    function confirmUndo() {
        if (pendingId && undoDialog.acceptEnabled) {
            undoingId = pendingId
            undoImportRequested(undoingId)
        }
    }

    function retry() {
        startLoading()
        activityRequested()
    }

    function cancelUndo() {
        pendingId = ""
        pendingAction = ""
        confirming = false
        undoPreview = ({})
    }

    function whenText(time) {
        const locale = activity.dateLocale
        const date = locale.dateFormat(Locale.LongFormat).replace(/d{4}[,\s]*/g, "").replace(/M{4}/g, "MMM").replace(/[,\s]+$/, "").trim()
        return new Date(time).toLocaleString(locale, date + " " + locale.timeFormat(Locale.ShortFormat))
    }

    function actionText(item) {
        return item.action === "export" ? qsTr("Export") : item.action === "inbox" ? qsTr("Saved while locked") : qsTr("Import")
    }

    function showDevice(item) {
        return activity.currentDevice.length > 0 && item.device && item.device.length > 0 && item.device !== activity.currentDevice
    }

    function importCounts(outcome) {
        const counts = ({})
        for (const part of String(outcome || "").split(",")) {
            const match = /^(\d+)\s+(.+)$/.exec(part.trim())
            if (match) {
                counts[match[2]] = parseInt(match[1], 10)
            }
        }
        return counts
    }

    function canUndo(item) {
        if (item.undone !== null && item.undone !== undefined) {
            return false
        }
        if (item.action === "inbox") {
            return true
        }
        if (item.action !== "import") {
            return false
        }
        const counts = importCounts(item.outcome)
        if (Object.keys(counts).length === 0) {
            return true
        }
        return ["added", "replaced", "copied", "updated", "renamed"].some(key => (counts[key] || 0) > 0)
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
        const counts = importCounts(outcome)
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
            parts.push(copies === 1 ? qsTr("1 entry copied") : qsTr("%1 entries copied").arg(copies))
        }
        if (skipped > 0) {
            parts.push(qsTr("%1 skipped by you").arg(skipped))
        }
        if (duplicates > 0) {
            parts.push(duplicates === 1 ? qsTr("1 duplicate skipped") : qsTr("%1 duplicates skipped").arg(duplicates))
        }
        if (recycle > 0) {
            parts.push(recycle === 1 ? qsTr("1 entry left in the recycle bin") : qsTr("%1 entries left in the recycle bin").arg(recycle))
        }
        return parts.length > 0 ? parts.join(" · ") : qsTr("The file holds nothing new")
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
            hint: qsTr("Back")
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
            id: emptyState
            anchors.fill: parent
            anchors.topMargin: activity.embedded ? theme.spaceHuge * 2 : 0
            visible: activity.loaded && activity.items.length === 0 && activity.error.length === 0
            titleObjectName: "activityEmptyTitle"
            title: qsTr("Nothing here yet")
            text: qsTr("Imports, exports and saves made while locked appear here.")
            actionText: qsTr("Import from a file…")
            actionObjectName: "journalEmptyImport"
            onActionTriggered: activity.importRequested()
        }

        EmptyState {
            id: failedState
            anchors.fill: parent
            anchors.topMargin: activity.embedded ? theme.spaceHuge * 2 : 0
            visible: activity.items.length === 0 && activity.error.length > 0
            titleObjectName: "activityErrorTitle"
            title: qsTr("Could not load the journal")
            text: activity.error
            actionText: qsTr("Try again")
            actionObjectName: "activityRetry"
            onActionTriggered: activity.retry()
        }

        TesseraBusyIndicator {
            objectName: "activityLoading"
            visible: !activity.loaded && activity.items.length === 0 && activity.error.length === 0
            running: visible
            anchors.centerIn: parent
            width: 24
            height: 24
        }

        Label {
            id: errorLine
            objectName: "activityError"
            visible: activity.items.length > 0 && activity.error.length > 0
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            wrapMode: Text.WordWrap
            text: activity.error
            color: theme.danger
            font.pixelSize: theme.fontSmall
        }

        Rectangle {
            visible: activity.items.length > 0
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.topMargin: activity.errorSpace
            height: Math.min(activityList.contentHeight + 2, parent.height - activity.errorSpace)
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
                                        visible: activity.canUndo(activityRow.modelData)
                                        variant: "quiet"
                                        flush: true
                                        compact: true
                                        fontSize: theme.fontSmall
                                        text: qsTr("Undo")
                                        Accessible.name: qsTr("Undo: %1, %2").arg(activity.actionText(activityRow.modelData)).arg(activity.whenText(activityRow.modelData.time))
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

    UndoImportDialog {
        id: undoDialog
        objectName: "undoDialog"
        visible: activity.confirming
        action: activity.pendingAction
        preview: activity.undoPreview
        busy: activity.busy
        titleObjectName: "undoDialogTitle"
        messageObjectName: "undoConfirmText"
        acceptText: qsTr("Undo")
        acceptObjectName: "undoConfirm"
        rejectObjectName: "undoCancel"
        onAccepted: activity.confirmUndo()
        onRejected: activity.cancelUndo()
        onClosed: if (activity.confirming) activity.cancelUndo()
    }
}
