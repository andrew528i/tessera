import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: removeDeviceDialog
    required property var main
    parent: Overlay.overlay
    visible: main.removeDeviceOpen
    title: qsTr("Remove this device?")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 420
    contentItem: ColumnLayout {
        spacing: theme.spaceM
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("The device loses access to the vault and will not receive new changes.")
            color: theme.windowText
            font.pixelSize: theme.fontSmall
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("If the device was lost or stolen, change the master password afterwards.")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        OverlayButton { objectName: "changePasswordLink"; variant: "quiet"; fontSize: 11; text: qsTr("Change master password"); onClicked: { main.removeDeviceOpen = false; main.selectSection("settings"); main.changePasswordOpen = true } }
    }
    standardButtons: Dialog.Ok | Dialog.Cancel
    onAccepted: main.api.removeDevice(main.removeDeviceFingerprint)
    onClosed: main.removeDeviceOpen = false

    TesseraPalette { id: theme }
}
