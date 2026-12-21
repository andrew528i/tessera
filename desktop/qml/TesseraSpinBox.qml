import QtQuick
import QtQuick.Controls.Basic

SpinBox {
    id: box

    implicitHeight: theme.fieldHeight
    font.pixelSize: theme.fontBody

    TesseraPalette { id: theme }

    contentItem: TextInput {
        text: box.displayText
        font: box.font
        color: box.enabled ? theme.windowText : theme.faint
        selectionColor: theme.highlight
        selectedTextColor: theme.highlightedText
        horizontalAlignment: Qt.AlignHCenter
        verticalAlignment: Qt.AlignVCenter
        readOnly: !box.editable
        validator: box.validator
        inputMethodHints: Qt.ImhFormattedNumbersOnly
    }

    up.indicator: Rectangle {
        x: box.mirrored ? 0 : box.width - width
        height: box.height
        implicitWidth: theme.controlHeightCompact
        color: box.up.pressed ? theme.mid : box.up.hovered ? theme.midlight : "transparent"
        radius: theme.radiusM
        Icon {
            anchors.centerIn: parent
            name: "plus"
            size: 12
            color: box.value < box.to ? theme.windowText : theme.faint
        }
    }

    down.indicator: Rectangle {
        x: box.mirrored ? box.width - width : 0
        height: box.height
        implicitWidth: theme.controlHeightCompact
        color: box.down.pressed ? theme.mid : box.down.hovered ? theme.midlight : "transparent"
        radius: theme.radiusM
        Icon {
            anchors.centerIn: parent
            name: "minus"
            size: 12
            color: box.value > box.from ? theme.windowText : theme.faint
        }
    }

    background: Rectangle {
        implicitWidth: 110
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: box.activeFocus ? theme.highlight : theme.mid
    }
}
