import QtQuick
import QtQuick.Layouts
import QtQuick.Window

Item {
    id: reveal
    property bool open: true
    default property alias content: holder.data
    readonly property Item item: holder.children.length > 0 ? holder.children[0] : null
    property real fullHeight: item ? item.implicitHeight : 0
    property real fraction: open ? 1 : 0
    readonly property bool moving: motion.running
    property int key: -1
    property bool fitItem: true

    Layout.fillWidth: true
    implicitHeight: Math.round(fullHeight * fraction)
    visible: fraction > 0
    clip: moving
    opacity: fraction

    Behavior on fraction {
        enabled: !theme.reducedMotion && reveal.Window.window !== null && reveal.Window.window.visible
        NumberAnimation { id: motion; duration: theme.motionStandard; easing.type: Easing.OutCubic }
    }

    onItemChanged: if (item && fitItem) item.width = Qt.binding(() => holder.width)
    onMovingChanged: report(moving)
    Component.onDestruction: if (moving) report(false)

    function report(state) {
        const surface = Window.window
        if (surface && surface.noteMoving) {
            if (key < 0) {
                key = surface.revealKey()
            }
            surface.noteMoving(key, state)
        }
    }

    TesseraPalette { id: theme }

    Item {
        id: holder
        width: reveal.width
        height: reveal.fullHeight
    }
}
