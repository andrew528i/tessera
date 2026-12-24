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
        Layout.alignment: Qt.AlignHCenter
        text: qsTr("Nothing happens after scanning?")
        onClicked: help.open = true
    }
    Label {
        objectName: "connectionHelp"
        visible: help.open
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: qsTr("Connect both devices to the same network, not to a guest one: guest networks often keep devices apart. Turn off VPN on both and scan again.")
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
}
