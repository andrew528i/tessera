import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: field
    objectName: "searchField"
    implicitWidth: 200
    implicitHeight: 42
    radius: 8
    color: palette.base
    border.width: 1
    border.color: fieldInput.activeFocus ? palette.highlight : palette.mid
    property alias text: fieldInput.text
    property alias input: fieldInput
    property string placeholder: ""
    readonly property bool active: fieldInput.activeFocus

    signal edited(string text)
    signal nextRequested()
    signal previousRequested()
    signal accepted()
    signal escapePressed()
    signal questionPressed()
    signal controlPressed()
    signal controlReleased()

    TesseraPalette { id: palette }

    function focusInput() {
        fieldInput.forceActiveFocus()
    }

    function selectAll() {
        fieldInput.selectAll()
    }

    function clear() {
        fieldInput.clear()
    }

    Item {
        objectName: "searchIcon"
        anchors.left: parent.left
        anchors.leftMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        width: 16
        height: 16

        Rectangle {
            x: 1
            y: 1
            width: 10
            height: 10
            radius: 5
            color: "transparent"
            border.width: 1.6
            border.color: palette.placeholderText
        }
        Rectangle {
            x: 9.2
            y: 9.2
            width: 5.2
            height: 1.7
            radius: 0.85
            color: palette.placeholderText
            rotation: 45
            transformOrigin: Item.TopLeft
        }
    }

    Label {
        anchors.left: parent.left
        anchors.leftMargin: 36
        anchors.right: clearSearch.left
        anchors.rightMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        visible: field.placeholder.length > 0 && fieldInput.text.length === 0
        text: field.placeholder
        color: palette.placeholderText
        font.pixelSize: 13
        elide: Text.ElideRight
        Accessible.role: Accessible.StaticText
        Accessible.name: field.placeholder
    }

    TextInput {
        id: fieldInput
        objectName: "searchInput"
        anchors.left: parent.left
        anchors.right: clearSearch.left
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 36
        anchors.rightMargin: 8
        color: palette.windowText
        selectionColor: palette.highlight
        selectedTextColor: palette.highlightedText
        selectByMouse: true
        font.pixelSize: 13
        clip: true
        Accessible.role: Accessible.EditableText
        Accessible.name: field.placeholder
        onTextChanged: field.edited(text)
        Keys.onDownPressed: event => {
            field.nextRequested()
            event.accepted = true
        }
        Keys.onUpPressed: event => {
            field.previousRequested()
            event.accepted = true
        }
        Keys.onReturnPressed: event => {
            field.accepted()
            event.accepted = true
        }
        Keys.onEnterPressed: event => {
            field.accepted()
            event.accepted = true
        }
        Keys.onEscapePressed: event => {
            field.escapePressed()
            event.accepted = true
        }
        Keys.onPressed: event => {
            if (event.key === Qt.Key_Question) {
                field.questionPressed()
                event.accepted = true
            } else if (event.key === Qt.Key_Control) {
                field.controlPressed()
                event.accepted = false
            } else {
                event.accepted = false
            }
        }
        Keys.onReleased: event => {
            if (event.key === Qt.Key_Control) {
                field.controlReleased()
            }
            event.accepted = false
        }
    }

    Rectangle {
        id: clearSearch
        anchors.right: parent.right
        anchors.rightMargin: 6
        anchors.verticalCenter: parent.verticalCenter
        width: 30
        height: 30
        radius: 7
        visible: fieldInput.text.length > 0
        color: clearMouse.containsMouse ? Qt.rgba(palette.windowText.r, palette.windowText.g, palette.windowText.b, 0.08) : "transparent"

        Label {
            anchors.centerIn: parent
            text: "×"
            color: palette.placeholderText
            font.pixelSize: 17
        }
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Clear search")
        MouseArea {
            id: clearMouse
            objectName: "clearSearchButton"
            anchors.fill: parent
            hoverEnabled: true
            onClicked: {
                field.clear()
                field.focusInput()
            }
        }
    }
}
