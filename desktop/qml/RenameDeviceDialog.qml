import QtQuick
import QtQuick.Controls.Basic

Dialog {
    id: renameDeviceDialog
    required property var main
    parent: Overlay.overlay
    visible: main.renameDeviceOpen
    title: qsTr("Rename device")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 340
    contentItem: LabeledField { label: qsTr("Device name"); text: main.dialogName; onEdited: text => main.dialogName = text }
    standardButtons: Dialog.Ok | Dialog.Cancel
    onAccepted: main.api.renameDevice(main.renameDeviceFingerprint, main.dialogName.trim())
    onClosed: main.renameDeviceOpen = false
}
