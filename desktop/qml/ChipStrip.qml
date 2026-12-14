import QtQuick
import QtQuick.Controls.Basic

Item {
    id: strip
    property var model: []
    property string current: ""
    property string prefix: "chip"
    property string extra: ""
    property color background: theme.window
    property color chipColor: theme.base
    readonly property int fade: 22
    readonly property int count: list.count
    implicitHeight: 28

    signal picked(string name)
    signal extraPicked()

    function indexOf(name) {
        const items = strip.model || []
        for (let index = 0; index < items.length; ++index) {
            const item = items[index]
            if ((item.name !== undefined ? item.name : item) === name) {
                return index
            }
        }
        return -1
    }

    function reveal() {
        const index = indexOf(current)
        if (index < 0) {
            return
        }
        list.positionViewAtIndex(index, ListView.Contain)
        const item = list.itemAtIndex(index)
        if (!item) {
            return
        }
        const limit = Math.max(0, list.contentWidth - list.width)
        const start = item.x - (index > 0 ? fade : 0)
        const end = item.x + item.width + fade - list.width
        if (list.contentX > start) {
            list.contentX = Math.max(0, start)
        } else if (list.contentX < end) {
            list.contentX = Math.min(limit, end)
        }
    }

    onCurrentChanged: Qt.callLater(reveal)
    onModelChanged: Qt.callLater(reveal)

    TesseraPalette { id: theme }

    ListView {
        id: list
        objectName: strip.prefix + "List"
        anchors.fill: parent
        orientation: ListView.Horizontal
        model: strip.model
        clip: true
        spacing: 4
        interactive: contentWidth > width
        boundsBehavior: Flickable.StopAtBounds
        highlightMoveDuration: 0

        footer: Item {
            visible: strip.extra.length > 0
            width: visible ? extraChip.width + 4 : 0
            height: 28

            Rectangle {
                id: extraChip
                objectName: strip.prefix + "Extra"
                x: 4
                width: extraLabel.implicitWidth + 22
                height: 28
                radius: 14
                color: extraMouse.containsMouse ? theme.mid : "transparent"
                border.width: 1
                border.color: theme.mid

                Label {
                    id: extraLabel
                    anchors.centerIn: parent
                    text: strip.extra
                    color: theme.highlight
                    font.pixelSize: 11
                }
                MouseArea {
                    id: extraMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: strip.enabled
                    onClicked: strip.extraPicked()
                }
            }
        }

        delegate: Rectangle {
            id: chip
            required property var modelData
            required property int index
            readonly property string name: modelData.name !== undefined ? modelData.name : modelData
            readonly property string label: modelData.label !== undefined ? modelData.label : name
            readonly property bool selected: strip.current === name
            readonly property color tint: modelData.tint !== undefined ? modelData.tint : theme.windowText
            objectName: strip.prefix + ":" + name
            width: Math.min(180, chipText.implicitWidth + 24)
            height: 28
            radius: 14
            color: selected ? tint : chipMouse.containsMouse ? theme.mid : strip.chipColor

            Label {
                id: chipText
                anchors.fill: parent
                anchors.leftMargin: 11
                anchors.rightMargin: 11
                text: chip.label
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                color: chip.selected ? theme.window : chip.tint
                font.pixelSize: 11
                font.weight: chip.selected ? Font.DemiBold : Font.Normal
            }
            MouseArea {
                id: chipMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: strip.enabled
                onClicked: strip.picked(chip.name)
            }
        }

        WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            onWheel: event => {
                const delta = event.angleDelta.x !== 0 ? event.angleDelta.x : event.angleDelta.y
                const limit = Math.max(0, list.contentWidth - list.width)
                list.contentX = Math.max(0, Math.min(limit, list.contentX - delta))
            }
        }
    }

    Rectangle {
        objectName: strip.prefix + "FadeStart"
        visible: list.contentX > 1
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: strip.fade
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: strip.background }
            GradientStop { position: 1; color: Qt.rgba(strip.background.r, strip.background.g, strip.background.b, 0) }
        }
    }

    Rectangle {
        objectName: strip.prefix + "FadeEnd"
        visible: list.contentX < list.contentWidth - list.width - 1
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: strip.fade
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.rgba(strip.background.r, strip.background.g, strip.background.b, 0) }
            GradientStop { position: 1; color: strip.background }
        }
    }
}
