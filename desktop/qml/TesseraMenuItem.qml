import QtQuick
import QtQuick.Controls.Basic

MenuItem {
    id: item
    property bool danger: false
    readonly property TesseraPalette theme: TesseraPalette {}

    implicitWidth: Math.max(160, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: visible ? theme.controlHeightCompact : 0
    leftPadding: theme.spaceL
    rightPadding: theme.spaceL
    spacing: theme.spaceS

    contentItem: Label {
        leftPadding: item.checkable ? item.indicator.width + item.spacing : 0
        rightPadding: item.subMenu ? item.arrow.width + item.spacing : 0
        text: item.text
        color: !item.enabled ? item.theme.faint : item.danger ? item.theme.danger : item.theme.windowText
        font.pixelSize: item.theme.fontBody
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
    }

    indicator: Icon {
        x: item.leftPadding
        y: (item.height - height) / 2
        visible: item.checkable
        name: item.checked ? "check" : ""
        color: item.theme.highlight
        size: 14
    }

    arrow: Icon {
        x: item.width - width - item.rightPadding
        y: (item.height - height) / 2
        visible: !!item.subMenu
        name: "chevronRight"
        color: item.theme.placeholderText
        size: 12
    }

    background: Rectangle {
        implicitWidth: 160
        radius: item.theme.radiusS
        color: item.highlighted ? item.theme.selection : "transparent"
    }
}
