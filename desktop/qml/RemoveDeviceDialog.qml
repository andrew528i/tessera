import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: removeDeviceDialog
    required property var main
    objectName: "removeDeviceDialog"
    visible: main.removeDeviceOpen
    title: main.removeDeviceName.length > 0 ? qsTr("Remove %1?").arg(main.removeDeviceName) : qsTr("Remove this device?")
    message: qsTr("It stops syncing for good. To use it again, reset Tessera on it and add it as a new device.")
    acceptText: qsTr("Remove device")
    acceptVariant: "danger"
    rejectText: qsTr("Cancel")
    acceptObjectName: "removeDeviceAccept"
    rejectObjectName: "removeDeviceCancel"
    onAccepted: main.api.removeDevice(main.removeDeviceFingerprint)
    onClosed: main.removeDeviceOpen = false

    TesseraPalette { id: theme }

    Label {
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        text: qsTr("If the device was lost or stolen, change the master password afterwards.")
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
    OverlayButton { objectName: "changePasswordLink"; variant: "quiet"; flush: true; compact: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Change master password"); onClicked: { main.removeDeviceOpen = false; main.selectSection("settings"); main.changePasswordOpen = true } }
}
