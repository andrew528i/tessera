import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: field
    objectName: "searchField"
    implicitWidth: 200
    implicitHeight: 42
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: fieldInput.activeFocus ? theme.highlight : theme.mid
    property alias text: fieldInput.text
    property alias input: fieldInput
    property string placeholder: ""
    property string shortcut: ""
    readonly property bool active: fieldInput.activeFocus

    signal edited(string text)
    signal nextRequested()
    signal previousRequested()
    signal accepted()
    signal escapePressed()
    signal questionPressed()
    signal controlPressed()
    signal controlReleased()

    TesseraPalette { id: theme }

    HoverHandler { id: fieldHover }

    Hint {
        objectName: "searchHint"
        label: field.placeholder
        keys: field.shortcut
        wanted: fieldHover.hovered && !fieldInput.activeFocus && keys.length > 0
    }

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
        anchors.leftMargin: theme.spaceXl
        anchors.verticalCenter: parent.verticalCenter
        width: 16
        height: 16

        Rectangle {
            x: 1
            y: 1
            width: 10
            height: 10
            radius: theme.radiusS
            color: "transparent"
            border.width: 1.6
            border.color: theme.placeholderText
        }
        Rectangle {
            x: 9.2
            y: 9.2
            width: 5.2
            height: 1.7
            radius: 0.85
            color: theme.placeholderText
            rotation: 45
            transformOrigin: Item.TopLeft
        }
    }

    Label {
        anchors.left: parent.left
        anchors.leftMargin: 36
        anchors.right: clearSearch.left
        anchors.rightMargin: theme.spaceM
        anchors.verticalCenter: parent.verticalCenter
        visible: field.placeholder.length > 0 && fieldInput.text.length === 0
        text: field.placeholder
        color: theme.placeholderText
        font.pixelSize: theme.fontBody
        elide: Text.ElideRight
        Accessible.ignored: true
    }

    TextInput {
        id: fieldInput
        objectName: "searchInput"
        activeFocusOnTab: true
        anchors.left: parent.left
        anchors.right: clearSearch.left
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 36
        anchors.rightMargin: theme.spaceM
        color: theme.windowText
        selectionColor: theme.highlight
        selectedTextColor: theme.highlightedText
        selectByMouse: true
        font.pixelSize: theme.fontBody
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
        objectName: "clearSearchControl"
        anchors.right: parent.right
        anchors.rightMargin: theme.spaceS
        anchors.verticalCenter: parent.verticalCenter
        width: 30
        height: 30
        radius: theme.radiusM
        visible: fieldInput.text.length > 0
        activeFocusOnTab: visible
        border.width: activeFocus && theme.keyboard ? 1 : 0
        border.color: theme.highlight
        color: clearMouse.containsMouse ? Qt.rgba(theme.windowText.r, theme.windowText.g, theme.windowText.b, 0.08) : "transparent"

        function clearAndFocus() {
            field.clear()
            field.focusInput()
        }

        Keys.onReturnPressed: event => {
            clearSearch.clearAndFocus()
            event.accepted = true
        }
        Keys.onEnterPressed: event => {
            clearSearch.clearAndFocus()
            event.accepted = true
        }
        Keys.onSpacePressed: event => {
            clearSearch.clearAndFocus()
            event.accepted = true
        }

        Icon {
            anchors.centerIn: parent
            name: "close"
            color: theme.placeholderText
            size: 14
        }
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Clear search")
        Accessible.onPressAction: clearSearch.clearAndFocus()
        MouseArea {
            id: clearMouse
            objectName: "clearSearchButton"
            anchors.fill: parent
            hoverEnabled: true
            onClicked: clearSearch.clearAndFocus()
        }
    }
}
