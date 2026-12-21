import QtQuick

Rectangle {
    id: toggle
    objectName: "toggle"
    property bool checked: false
    property string label: parent && parent.label !== undefined ? parent.label : ""
    signal toggled()
    function clicked() { toggle.toggled() }
    width: 40
    height: 22
    radius: height / 2
    color: checked ? theme.highlight : theme.mid
    border.width: 1
    border.color: activeFocus ? theme.windowText : (checked ? theme.highlight : theme.faint)
    Accessible.role: Accessible.CheckBox
    Accessible.name: label
    Accessible.checkable: true
    Accessible.checked: checked
    activeFocusOnTab: true
    Keys.onSpacePressed: toggle.toggled()
    Keys.onReturnPressed: toggle.toggled()
    Keys.onEnterPressed: toggle.toggled()

    TesseraPalette { id: theme }

    Rectangle {
        width: 16
        height: 16
        radius: theme.radiusM
        y: 3
        x: toggle.checked ? toggle.width - width - 3 : 3
        color: toggle.checked ? theme.highlightedText : theme.placeholderText
        Behavior on x { NumberAnimation { duration: 90 } }
    }
    MouseArea {
        anchors.fill: parent
        onClicked: toggle.toggled()
    }
}
