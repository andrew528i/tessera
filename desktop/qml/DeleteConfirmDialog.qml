import QtQuick

AppDialog {
    id: deleteConfirmDialog
    required property var main
    objectName: "deleteConfirmDialog"
    visible: main.deleteConfirmOpen
    title: main.deleteConfirmPaths.length === 1 ? qsTr("Move this entry to the trash?") : qsTr("Move %1 entries to the trash?").arg(main.deleteConfirmPaths.length)
    message: qsTr("Restorable for 30 days")
    acceptText: qsTr("Move to trash")
    acceptVariant: "danger"
    rejectText: qsTr("Cancel")
    acceptObjectName: "deleteConfirmAccept"
    rejectObjectName: "deleteConfirmCancel"
    onAccepted: main.confirmDeleteSelected()
    onRejected: main.deleteConfirmOpen = false
    onClosed: main.deleteConfirmOpen = false
}
