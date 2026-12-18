import QtQuick
import QtQuick.Controls.Basic

Button {
    id: control
    property string variant: "normal"
    property bool iconTile: false
    property bool alignLeft: false
    property int fontSize: 11
    property bool flush: false
    property int iconSize: 16
    readonly property color dangerColor: palette.danger
    readonly property bool primary: variant === "primary"
    readonly property bool danger: variant === "danger"
    readonly property bool quiet: variant === "quiet"
    readonly property bool selected: variant === "selected"

    implicitWidth: flush ? contentItem.implicitWidth : Math.max(64, contentItem.implicitWidth + 20)
    implicitHeight: iconTile ? 40 : 32
    padding: flush ? 0 : 8
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.role: Accessible.Button
    Accessible.name: control.text.length > 0 ? control.text : control.ToolTip.text
    ToolTip.delay: 500

    TesseraPalette { id: palette }

    contentItem: Item {
        implicitWidth: contentRow.implicitWidth
        implicitHeight: contentRow.implicitHeight

        Row {
            id: contentRow
            x: control.alignLeft ? 12 : (parent.width - width) / 2
            y: (parent.height - height) / 2
            spacing: control.iconTile ? 8 : 5

            EntryIcon {
                objectName: "buttonIconTile"
                visible: control.iconTile && control.icon.source.toString().length > 0
                title: control.text
                source: control.icon.source
                size: 30
            }
            Image {
                objectName: "buttonIcon"
                visible: !control.iconTile && control.icon.source.toString().length > 0
                source: control.icon.source
                width: visible ? control.iconSize : 0
                height: visible ? control.iconSize : 0
                sourceSize.width: control.iconSize
                sourceSize.height: control.iconSize
                fillMode: Image.PreserveAspectFit
                smooth: true
            }
            Label {
                visible: control.text.length > 0
                text: control.text
                horizontalAlignment: control.alignLeft ? Text.AlignLeft : Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
                color: !control.enabled ? palette.placeholderText
                    : control.primary ? palette.highlightedText
                    : control.selected ? palette.highlightedText
                    : control.quiet ? palette.highlight
                    : control.danger ? control.dangerColor : palette.buttonText
                font.pixelSize: control.fontSize
                font.weight: control.primary || control.selected ? Font.DemiBold : Font.Normal
            }
        }
    }

    background: Rectangle {
        radius: 6
        border.width: control.activeFocus || control.selected ? 1 : (control.primary || control.quiet ? 0 : 1)
        border.color: control.activeFocus ? palette.highlight
            : control.selected ? palette.highlight
            : control.danger ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.42)
            : palette.mid
        color: control.quiet ? (control.pressed ? palette.mid : control.hovered ? palette.midlight : "transparent")
            : !control.enabled ? palette.button
            : control.selected && control.pressed ? Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.32)
            : control.selected && control.hovered ? Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.28)
            : control.selected ? Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.22)
            : control.primary && control.pressed ? Qt.darker(palette.highlight, 1.15)
            : control.primary && control.hovered ? Qt.lighter(palette.highlight, 1.08)
            : control.primary ? palette.highlight
            : control.danger && control.pressed ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.24)
            : control.danger && control.hovered ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.16)
            : control.danger ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.10)
            : control.pressed ? palette.mid
            : control.hovered ? palette.midlight : palette.button
    }
}
