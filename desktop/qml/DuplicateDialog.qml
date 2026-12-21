import QtQuick

AppDialog {
    id: duplicateDialog
    required property var main
    visible: main.duplicateOpen
    title: qsTr("This entry already exists")
    message: main.duplicateMessage.length > 0 ? main.duplicateMessage : qsTr("An entry with these values already exists in the vault.")
    acceptText: qsTr("Open saved")
    rejectText: qsTr("Keep editing")
    acceptObjectName: "duplicateOpenSaved"
    rejectObjectName: "duplicateKeepEditing"
    onAccepted: main.openDuplicateSaved()
    onClosed: main.duplicateOpen = false
}
