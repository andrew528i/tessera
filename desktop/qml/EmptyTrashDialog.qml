import QtQuick

AppDialog {
    id: emptyTrashDialog
    required property var main
    visible: main.emptyTrashOpen
    title: qsTr("Empty the trash?")
    message: qsTr("Everything in the trash is deleted forever.")
    acceptText: qsTr("Empty trash")
    acceptVariant: "danger"
    rejectText: qsTr("Cancel")
    acceptObjectName: "emptyTrashAccept"
    rejectObjectName: "emptyTrashCancel"
    onAccepted: main.api.emptyTrash(JSON.stringify(main.trash.map(entry => entry.path)))
    onClosed: main.emptyTrashOpen = false
}
