import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

RowLayout {
    id: settingsRow
    property string label: ""
    property color labelColor: theme.windowText
    Layout.fillWidth: true
    Layout.leftMargin: theme.spaceXl
    Layout.rightMargin: theme.spaceXl
    Layout.topMargin: theme.rowPaddingV
    Layout.bottomMargin: theme.rowPaddingV
    spacing: theme.spaceXl

    TesseraPalette { id: theme }

    Label {
        Layout.fillWidth: true
        Layout.minimumWidth: 80
        Layout.alignment: Qt.AlignVCenter
        text: settingsRow.label
        color: settingsRow.labelColor
        font.pixelSize: theme.fontBody
        wrapMode: Text.WordWrap
    }
}
