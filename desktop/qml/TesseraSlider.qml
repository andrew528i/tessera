import QtQuick
import QtQuick.Controls.Basic

Slider {
    id: slider

    TesseraPalette { id: theme }

    background: Rectangle {
        x: slider.leftPadding
        y: slider.topPadding + (slider.availableHeight - height) / 2
        implicitWidth: 200
        implicitHeight: theme.spaceXs
        width: slider.availableWidth
        height: implicitHeight
        radius: height / 2
        color: theme.mid

        Rectangle {
            width: slider.visualPosition * parent.width
            height: parent.height
            radius: height / 2
            color: slider.enabled ? theme.highlight : theme.faint
        }
    }

    handle: Rectangle {
        x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
        y: slider.topPadding + (slider.availableHeight - height) / 2
        implicitWidth: 18
        implicitHeight: 18
        radius: width / 2
        color: slider.pressed ? theme.midlight : theme.base
        border.width: slider.activeFocus && theme.keyboard ? 2 : 1
        border.color: slider.activeFocus && theme.keyboard ? theme.highlight : theme.placeholderText
    }
}
