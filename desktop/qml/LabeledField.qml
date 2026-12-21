import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: labeledRoot
    property string label: ""
    property alias text: field.text
    property alias field: field
    property bool secret: false
    property bool echo: false
    signal edited(string text)
    Layout.fillWidth: true
    spacing: 4

    TesseraPalette { id: theme }

    Label {
        text: parent.label
        color: theme.placeholderText
        font.pixelSize: 11
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 34
        radius: 7
        color: theme.base
        border.width: 1
        border.color: field.activeFocus ? theme.highlight : theme.mid
        TextInput {
            id: field
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            font.pixelSize: 13
            echoMode: parent.parent.secret && !parent.parent.echo ? TextInput.Password : TextInput.Normal
            clip: true
            onTextEdited: labeledRoot.edited(text)
        }
    }
}
