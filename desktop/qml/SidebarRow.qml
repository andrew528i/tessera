import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import "Groups.js" as Groups

Rectangle {
    id: sectionRow
    required property var bar
    required property string name
    readonly property string title: bar.main.sectionTitle(name)
    readonly property string keys: bar.main.sectionKeys(name)
    readonly property bool current: bar.main.sidebarSection === name
    objectName: "section:" + name
    Layout.fillWidth: true
    Layout.preferredHeight: bar.main.height < 560 ? 28 : 34
    radius: theme.radiusM
    color: current ? theme.selection : sectionMouse.pressed ? theme.mid : sectionMouse.containsMouse ? theme.midlight : "transparent"
    border.width: activeFocus && theme.keyboard ? 2 : 0
    border.color: theme.highlight
    activeFocusOnTab: true
    Accessible.role: Accessible.PageTab
    Accessible.name: title
    Accessible.checkable: true
    Accessible.checked: current
    Accessible.selected: current
    Accessible.description: Groups.shownKeys(keys)
    Accessible.onPressAction: bar.main.selectSection(name)
    Keys.onReturnPressed: bar.main.selectSection(name)
    Keys.onEnterPressed: bar.main.selectSection(name)
    Keys.onSpacePressed: bar.main.selectSection(name)

    TesseraPalette { id: theme }

    Icon {
        x: (bar.rowWidth - width) / 2
        anchors.verticalCenter: parent.verticalCenter
        name: bar.sectionIcon(sectionRow.name)
        color: sectionRow.current ? theme.windowText : theme.placeholderText
        size: 16
    }
    Label {
        objectName: "sectionLabel"
        visible: !bar.rail
        x: bar.rowWidth
        width: bar.fullWidth - 2 * bar.margin - bar.rowWidth - theme.spaceL
        anchors.verticalCenter: parent.verticalCenter
        text: sectionRow.title
        color: sectionRow.current ? theme.windowText : theme.placeholderText
        font.pixelSize: theme.fontBody
        font.weight: sectionRow.current ? Font.DemiBold : Font.Normal
        elide: Text.ElideRight
    }
    Hint {
        objectName: "sectionHint"
        beside: bar.rail
        label: sectionRow.title
        keys: sectionRow.keys
        wanted: (sectionMouse.containsMouse && !sectionMouse.pressed || sectionRow.activeFocus) && (bar.rail || keys.length > 0)
    }
    MouseArea {
        id: sectionMouse
        anchors.fill: parent
        hoverEnabled: true
        onClicked: {
            bar.main.selectSection(sectionRow.name)
            const focused = sectionRow.Window.activeFocusItem
            if (focused) {
                focused.focus = false
            }
        }
    }
}
