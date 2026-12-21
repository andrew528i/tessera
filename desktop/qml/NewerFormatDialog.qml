import QtQuick

AppDialog {
    id: newerFormatDialog
    required property var main
    objectName: "newerFormatDialog"
    visible: main.newerFormatOpen
    title: qsTr("Update Tessera")
    message: qsTr("Another device has a newer version, so some things are hidden here.")
    messageObjectName: "newerFormatHelp"
    acceptText: qsTr("Update")
    rejectText: qsTr("Not now")
    acceptObjectName: "newerFormatUpdate"
    rejectObjectName: "newerFormatLater"
    onAccepted: main.api.openUrl(main.updateUrl)
    onClosed: main.newerFormatOpen = false
}
