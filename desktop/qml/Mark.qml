import QtQuick

Grid {
    property int size: 14
    readonly property int gap: Math.max(1, Math.round(size * 0.08))
    readonly property int tile: Math.floor((size - gap) / 2)
    columns: 2
    spacing: gap

    TesseraPalette { id: palette }

    Repeater {
        model: [palette.windowText, palette.highlight, palette.placeholderText, palette.windowText]

        Rectangle {
            required property color modelData
            width: parent.tile
            height: parent.tile
            radius: Math.max(1, Math.round(parent.tile * 0.22))
            color: modelData
        }
    }
}
