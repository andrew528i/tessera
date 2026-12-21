import QtQuick
import QtQuick.Controls.Basic

TextField {
    id: field

    implicitHeight: theme.fieldHeight
    leftPadding: theme.spaceL
    rightPadding: theme.spaceL
    color: theme.windowText
    placeholderTextColor: theme.placeholderText
    selectionColor: theme.highlight
    selectedTextColor: theme.highlightedText
    selectByMouse: true
    font.pixelSize: theme.fontBody
    Accessible.name: placeholderText

    TesseraPalette { id: theme }

    background: Rectangle {
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: field.activeFocus ? theme.highlight : theme.mid
        opacity: field.enabled ? 1 : 0.6
    }
}
