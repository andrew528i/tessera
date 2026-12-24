import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: help
    property bool open: false
    spacing: theme.spaceXs

    TesseraPalette { id: theme }

    OverlayButton {
        objectName: "connectionHelpButton"
        visible: !help.open
        variant: "quiet"
        compact: true
        Layout.fillWidth: true
        text: qsTr("Nothing happens after scanning?")
        onClicked: help.open = true
    }
    Label {
        objectName: "connectionHelp"
        visible: help.open
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: qsTr("Nothing came yet? The other device has to be in the same network as this computer: the same Wi-Fi or a cable to the same router, not a guest network and not mobile data. Turn off VPN on both.")
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
}
