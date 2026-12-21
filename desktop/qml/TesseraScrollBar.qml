import QtQuick
import QtQuick.Controls.Basic

ScrollBar {
    id: bar
    readonly property int thickness: bar.hovered || bar.pressed ? theme.spaceM : theme.spaceS

    policy: ScrollBar.AsNeeded
    minimumSize: 0.08
    padding: theme.spaceXxs
    visible: policy !== ScrollBar.AlwaysOff && size < 1

    TesseraPalette { id: theme }

    contentItem: Rectangle {
        implicitWidth: bar.horizontal ? 0 : bar.thickness
        implicitHeight: bar.horizontal ? bar.thickness : 0
        radius: Math.min(width, height) / 2
        color: bar.pressed ? theme.placeholderText : bar.hovered ? theme.faint : Qt.rgba(theme.faint.r, theme.faint.g, theme.faint.b, 0.7)
    }

    background: Item {}
}
