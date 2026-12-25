import QtQuick

Rectangle {
    id: toggle
    objectName: "toggle"
    property bool checked: false
    property string label: ""
    signal toggled()
    function clicked() { if (toggle.enabled) toggle.toggled() }
    width: 40
    height: 22
    radius: height / 2
    opacity: enabled ? 1 : 0.45
    color: checked ? (toggleMouse.containsMouse ? Qt.lighter(theme.highlight, 1.08) : theme.highlight) : theme.mid
    border.width: activeFocus && theme.keyboard ? 2 : 1
    border.color: activeFocus && theme.keyboard ? theme.windowText : (checked ? theme.highlight : toggleMouse.containsMouse ? theme.placeholderText : theme.faint)
    Behavior on color { enabled: !theme.reducedMotion; ColorAnimation { duration: theme.motionQuick } }
    Accessible.role: Accessible.CheckBox
    Accessible.name: label
    Accessible.checkable: true
    Accessible.checked: checked
    Accessible.onPressAction: toggle.clicked()
    activeFocusOnTab: true
    Keys.onSpacePressed: toggle.clicked()
    Keys.onReturnPressed: toggle.clicked()
    Keys.onEnterPressed: toggle.clicked()

    TesseraPalette { id: theme }

    Rectangle {
        width: 16
        height: 16
        radius: theme.radiusM
        y: 3
        x: toggle.checked ? toggle.width - width - 3 : 3
        color: toggle.checked ? theme.highlightedText : theme.placeholderText
        Behavior on x { enabled: !theme.reducedMotion; NumberAnimation { duration: theme.motionQuick; easing.type: Easing.OutCubic } }
    }
    MouseArea {
        id: toggleMouse
        anchors.fill: parent
        hoverEnabled: true
        onClicked: toggle.clicked()
    }
}
