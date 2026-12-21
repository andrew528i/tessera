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
    property string hint: ""
    signal edited(string text)
    Layout.fillWidth: true
    spacing: theme.spaceXs

    TesseraPalette { id: theme }

    Label {
        text: parent.label
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 34
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: field.activeFocus ? theme.highlight : theme.mid
        TextInput {
            id: field
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: theme.spaceL
            anchors.rightMargin: theme.spaceL
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            font.pixelSize: theme.fontBody
            echoMode: parent.parent.secret && !parent.parent.echo ? TextInput.Password : TextInput.Normal
            clip: true
            Accessible.role: Accessible.EditableText
            Accessible.name: labeledRoot.label
            Accessible.passwordEdit: labeledRoot.secret
            onTextEdited: labeledRoot.edited(text)
        }
    }
    Label { visible: labeledRoot.hint.length > 0 && field.text.length === 0; text: labeledRoot.hint; color: theme.placeholderText; font.pixelSize: theme.fontCaption }
}
