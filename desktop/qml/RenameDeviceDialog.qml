import QtQuick

AppDialog {
    id: renameDeviceDialog
    required property var main
    visible: main.renameDeviceOpen
    title: qsTr("Rename device")
    acceptText: qsTr("Rename")
    rejectText: qsTr("Cancel")
    acceptObjectName: "renameDeviceAccept"
    rejectObjectName: "renameDeviceCancel"
    onAccepted: main.api.renameDevice(main.renameDeviceFingerprint, main.dialogName.trim())
    onClosed: main.renameDeviceOpen = false

    LabeledField { label: qsTr("Device name"); text: main.dialogName; onEdited: text => main.dialogName = text }
}
