import QtQuick
import QtQuick.Controls.Basic

RadioButton {
    id: control
    TesseraPalette { id: palette }
    spacing: 8
    font.pixelSize: 12
    contentItem: Text {
        leftPadding: control.indicator.width + control.spacing
        text: control.text
        font: control.font
        color: control.enabled ? palette.windowText : palette.placeholderText
        verticalAlignment: Text.AlignVCenter
    }
    indicator: Rectangle {
        implicitWidth: 16
        implicitHeight: 16
        x: control.leftPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        radius: 8
        color: "transparent"
        border.width: control.checked ? 4 : 1
        border.color: !control.enabled ? palette.faint : (control.checked ? palette.highlight : palette.faint)
    }
}
