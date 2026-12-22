import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

RowLayout {
    id: settingsRow
    property string label: ""
    property string subtitle: ""
    property string icon: ""
    property color labelColor: theme.windowText
    Layout.fillWidth: true
    Layout.leftMargin: theme.spaceXl
    Layout.rightMargin: theme.spaceXl
    Layout.topMargin: theme.rowPaddingV
    Layout.bottomMargin: theme.rowPaddingV
    spacing: theme.spaceXl

    TesseraPalette { id: theme }

    Icon {
        visible: settingsRow.icon.length > 0
        name: settingsRow.icon
        color: theme.placeholderText
        size: 16
        Layout.alignment: Qt.AlignVCenter
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumWidth: 80
        Layout.alignment: Qt.AlignVCenter
        spacing: theme.spaceXxs
        Label {
            Layout.fillWidth: true
            text: settingsRow.label
            color: settingsRow.labelColor
            font.pixelSize: theme.fontBody
            wrapMode: Text.WordWrap
        }
        Label {
            Layout.fillWidth: true
            visible: settingsRow.subtitle.length > 0
            text: settingsRow.subtitle
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }
    }
}
