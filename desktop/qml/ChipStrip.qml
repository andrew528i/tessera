import QtQuick
import QtQuick.Controls.Basic

Item {
    id: strip
    property var model: []
    property string current: ""
    property string prefix: "chip"
    property string label: qsTr("Groups")
    property string extra: ""
    property color background: theme.window
    property color chipColor: theme.base
    property bool reorderable: false
    readonly property int fade: 22
    readonly property int count: list.count
    implicitHeight: 28

    signal picked(string name)
    signal extraPicked()
    signal dropped(string name)
    signal moved(int from, int to)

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
        spacing: theme.spaceXs
        interactive: contentWidth > width
        boundsBehavior: Flickable.StopAtBounds
        highlightMoveDuration: 0
        activeFocusOnTab: true
        Accessible.role: Accessible.PageTabList
        Accessible.name: strip.label
        Keys.onLeftPressed: event => {
            if (list.currentIndex > 0) {
                list.currentIndex -= 1
                strip.picked(list.currentItem.name)
            }
            event.accepted = true
        }
        Keys.onRightPressed: event => {
            if (list.currentIndex < list.count - 1) {
                list.currentIndex += 1
                strip.picked(list.currentItem.name)
            }
            event.accepted = true
        }
        Keys.onReturnPressed: event => {
            if (list.currentItem) {
                strip.picked(list.currentItem.name)
            }
            event.accepted = true
        }
        Keys.onEnterPressed: event => {
            if (list.currentItem) {
                strip.picked(list.currentItem.name)
            }
            event.accepted = true
        }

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
                radius: theme.radiusM
                color: extraMouse.containsMouse ? theme.mid : "transparent"
                border.width: 1
                border.color: theme.mid

                Label {
                    id: extraLabel
                    anchors.centerIn: parent
                    text: strip.extra
                    color: theme.highlight
                    font.pixelSize: theme.fontCaption
                }
                MouseArea {
                    id: extraMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: strip.enabled
                    onClicked: strip.extraPicked()
                }
                Accessible.role: Accessible.Button
                Accessible.name: strip.extra
                Accessible.onPressAction: strip.extraPicked()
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
            readonly property real viewLeft: Math.max(0, list.contentX - chip.x)
            readonly property real viewWidth: Math.max(0, Math.min(chip.width, list.contentX + list.width - chip.x) - chip.viewLeft)
            objectName: strip.prefix + ":" + name
            width: Math.min(180, chipText.implicitWidth + 2 * theme.chipPaddingH)
            height: 28
            radius: theme.radiusM
            color: selected ? tint : dropArea.containsDrag || (strip.reorderable && dropAreaG.groupDrag && dropAreaG.containsDrag) ? Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.3) : chipMouse.containsMouse ? theme.mid : strip.chipColor
            border.width: theme.keyboard && list.activeFocus && list.currentIndex === chip.index ? 1 : 0
            border.color: theme.highlight
            opacity: chipMouse.dragging ? 0.5 : 1
            Accessible.role: Accessible.Button
            Accessible.name: chip.label
            Accessible.checkable: true
            Accessible.checked: chip.selected
            Accessible.onPressAction: strip.picked(chip.name)
            property bool canReorder: strip.reorderable && chip.name !== ""
            Drag.active: chipMouse.dragging
            Drag.dragType: Drag.Automatic
            Drag.mimeData: chip.canReorder ? ({ "application/x-tessera-group": String(chip.index) }) : ({})
            Drag.hotSpot.x: chip.width / 2
            Drag.hotSpot.y: chip.height / 2
            DropArea {
                id: dropArea
                anchors.fill: parent
                keys: ["text/plain"]
                onDropped: drop => {
                    drop.accept()
                    strip.dropped(chip.name)
                }
            }

            DropArea {
                id: dropAreaG
                anchors.fill: parent
                keys: ["application/x-tessera-group"]
                property bool groupDrag: true
                onDropped: drop => {
                    if (!chip.canReorder) {
                        return
                    }
                    const from = parseInt(drop.getData("application/x-tessera-group"), 10)
                    drop.accept()
                    if (!Number.isNaN(from) && from !== chip.index) {
                        strip.moved(from, chip.index)
                    }
                }
            }

            Label {
                id: chipText
                x: chip.viewLeft + (chip.viewWidth - width) / 2
                y: 0
                width: Math.max(0, Math.min(chip.width - 2 * theme.chipPaddingH, chip.viewWidth - 2 * theme.chipPaddingH))
                height: chip.height
                text: chip.label
                elide: chip.viewLeft > 0.5 ? Text.ElideLeft : Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                color: chip.selected ? theme.window : chip.tint
                font.pixelSize: theme.fontCaption
                font.weight: chip.selected ? Font.DemiBold : Font.Normal
            }
            MouseArea {
                id: chipMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: strip.enabled
                property bool dragging: false
                property point pressPoint
                onPressed: function(mouse) {
                    pressPoint = Qt.point(mouse.x, mouse.y)
                    dragging = false
                }
                onPositionChanged: function(mouse) {
                    if (pressed && chip.canReorder && !dragging && (Math.abs(mouse.x - pressPoint.x) + Math.abs(mouse.y - pressPoint.y)) > 10) {
                        dragging = true
                    }
                }
                onReleased: dragging = false
                onClicked: {
                    if (!dragging) {
                        strip.picked(chip.name)
                    }
                }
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
