import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

RowLayout {
    id: settingsRow
    property string label: ""
    property color labelColor: theme.windowText
    Layout.fillWidth: true
    Layout.leftMargin: 12
    Layout.rightMargin: 12
    Layout.topMargin: 9
    Layout.bottomMargin: 9
    spacing: 12

    TesseraPalette { id: theme }

    Label {
        Layout.fillWidth: true
        Layout.minimumWidth: 80
        Layout.alignment: Qt.AlignVCenter
        text: settingsRow.label
        color: settingsRow.labelColor
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
