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
    property string error: ""
    property string issue: ""
    property bool errorLine: true
    signal edited(string text)
    signal accepted()
    Layout.fillWidth: true
    spacing: theme.spaceXs
    onVisibleChanged: if (!visible) echo = false
    onTextChanged: if (text.length === 0) echo = false

    TesseraPalette { id: theme }

    Label {
        text: parent.label
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: theme.fieldHeight
        radius: theme.radiusM
        color: theme.base
        border.width: field.activeFocus ? 2 : 1
        border.color: field.activeFocus ? theme.highlight : (labeledRoot.error.length > 0 || (labeledRoot.issue.length > 0 && !field.activeFocus) ? theme.danger : theme.mid)
        TextInput {
            id: field
            objectName: labeledRoot.objectName.length > 0 ? labeledRoot.objectName + "Field" : ""
            anchors.left: parent.left
            anchors.right: labeledRoot.secret ? showToggle.left : parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: theme.spaceL
            anchors.rightMargin: labeledRoot.secret ? theme.spaceXs : theme.spaceL
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            font.pixelSize: theme.fontBody
            echoMode: labeledRoot.secret && !labeledRoot.echo ? TextInput.Password : TextInput.Normal
            clip: true
            activeFocusOnTab: true
            selectByMouse: true
            Accessible.role: Accessible.EditableText
            Accessible.name: labeledRoot.label
            Accessible.passwordEdit: labeledRoot.secret
            onTextEdited: labeledRoot.edited(text)
            Keys.onReturnPressed: function(event) { labeledRoot.accepted(); event.accepted = false }
            Keys.onEnterPressed: function(event) { labeledRoot.accepted(); event.accepted = false }
        }
        OverlayButton {
            id: showToggle
            visible: labeledRoot.secret
            objectName: labeledRoot.objectName.length > 0 ? labeledRoot.objectName + "Reveal" : ""
            variant: "quiet"
            flush: true
            iconName: labeledRoot.echo ? "eyeOff" : "eye"
            iconSize: 16
            Layout.alignment: Qt.AlignVCenter
            width: 34
            height: parent.height - 4
            x: parent.width - width - 2
            y: 2
            Accessible.name: labeledRoot.echo ? qsTr("Hide password") : qsTr("Show password")
            ToolTip.visible: hovered
            ToolTip.text: labeledRoot.echo ? qsTr("Hide password") : qsTr("Show password")
            onClicked: { labeledRoot.echo = !labeledRoot.echo; field.forceActiveFocus() }
        }
    }
    Label { visible: labeledRoot.hint.length > 0 && field.text.length === 0 && labeledRoot.error.length === 0 && labeledRoot.issue.length === 0; text: labeledRoot.hint; color: theme.placeholderText; font.pixelSize: theme.fontCaption }
    Label {
        Layout.fillWidth: true
        visible: (labeledRoot.errorLine && labeledRoot.error.length > 0) || labeledRoot.issue.length > 0
        text: labeledRoot.errorLine && labeledRoot.error.length > 0 ? labeledRoot.error : labeledRoot.issue
        color: labeledRoot.error.length > 0 || !field.activeFocus ? theme.danger : theme.placeholderText
        font.pixelSize: theme.fontSmall
        wrapMode: Text.WordWrap
    }
}
