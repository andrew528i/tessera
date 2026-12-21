import QtQuick

AppDialog {
    id: restoreVersionConfirm
    required property var main
    property var version: null
    title: qsTr("Restore this version?")
    message: qsTr("The current values stay in the history.")
    acceptText: qsTr("Restore")
    rejectText: qsTr("Cancel")
    acceptObjectName: "restoreVersionAccept"
    rejectObjectName: "restoreVersionCancel"
    onAccepted: main.restoreVersion(version)
}
