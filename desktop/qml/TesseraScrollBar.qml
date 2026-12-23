import QtQuick
import QtQuick.Controls.Basic

ScrollBar {
    id: bar
    readonly property int thickness: bar.hovered || bar.pressed ? theme.spaceM : theme.spaceXs

    policy: ScrollBar.AsNeeded
    minimumSize: 0.08
    padding: 0
    visible: policy !== ScrollBar.AlwaysOff && size < 1

    TesseraPalette { id: theme }

    contentItem: Rectangle {
        implicitWidth: bar.horizontal ? 0 : bar.thickness
        implicitHeight: bar.horizontal ? bar.thickness : 0
        radius: Math.min(width, height) / 2
        color: bar.pressed || bar.hovered ? theme.placeholderText : theme.faint
        Behavior on implicitWidth { enabled: !theme.reducedMotion; NumberAnimation { duration: theme.motionQuick; easing.type: Easing.OutCubic } }
        Behavior on implicitHeight { enabled: !theme.reducedMotion; NumberAnimation { duration: theme.motionQuick; easing.type: Easing.OutCubic } }
    }

    background: Item {}
}
