import QtQuick
import QtQuick.Controls.Basic

RadioButton {
    id: control
    TesseraPalette { id: theme }
    spacing: theme.spaceM
    font.pixelSize: theme.fontSmall
    contentItem: Text {
        leftPadding: control.indicator.width + control.spacing
        text: control.text
        font: control.font
        color: control.enabled ? theme.windowText : theme.placeholderText
        verticalAlignment: Text.AlignVCenter
    }
    indicator: Rectangle {
        implicitWidth: 16
        implicitHeight: 16
        x: control.leftPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        radius: theme.radiusM
        color: "transparent"
        border.width: control.checked ? 4 : 1
        border.color: !control.enabled ? theme.faint : (control.checked ? theme.highlight : theme.faint)
    }
}
