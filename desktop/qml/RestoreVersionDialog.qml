import QtQuick

AppDialog {
    id: restoreVersionConfirm
    required property var main
    property var version: null
    property string when: ""
    property string entryTitle: ""
    title: qsTr("Restore this version?")
    message: qsTr("The entry goes back to how it was then. The current version stays in the history.")
    acceptText: qsTr("Restore")
    rejectText: qsTr("Cancel")
    acceptObjectName: "restoreVersionAccept"
    rejectObjectName: "restoreVersionCancel"
    onAccepted: main.restoreVersion(version, qsTr("%1 is back to the version in use until %2.").arg(entryTitle || qsTr("The entry")).arg(when))
}
