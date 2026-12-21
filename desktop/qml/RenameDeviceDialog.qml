import QtQuick

AppDialog {
    id: renameDeviceDialog
    required property var main
    objectName: "renameDeviceDialog"
    visible: main.renameDeviceOpen
    title: qsTr("Rename device")
    acceptText: qsTr("Rename")
    rejectText: qsTr("Cancel")
    acceptObjectName: "renameDeviceAccept"
    rejectObjectName: "renameDeviceCancel"
    acceptEnabled: main.dialogName.trim().length > 0
    acceptHint: qsTr("Enter a name for the device.")
    onAccepted: main.api.renameDevice(main.renameDeviceFingerprint, main.dialogName.trim())
    onClosed: main.renameDeviceOpen = false

    LabeledField { objectName: "renameDeviceName"; label: qsTr("Device name"); text: main.dialogName; onEdited: text => main.dialogName = text }
}
