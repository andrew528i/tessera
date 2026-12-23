import QtQuick
import QtQuick.Controls.Basic

AbstractButton {
    id: pill
    property bool selected: false
    property bool toggleable: false
    property real maximumWidth: -1
    property string iconName: ""
    property color tint: theme.highlight
    property bool confirmed: false

    readonly property real textLimit: maximumWidth > 0 ? Math.max(0, maximumWidth - 2 * theme.spaceXl - (iconName.length > 0 ? 14 + theme.spaceS : 0)) : Infinity

    implicitWidth: contentItem.implicitWidth + 2 * theme.spaceXl
    implicitHeight: theme.controlHeightCompact
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.role: Accessible.Button
    Accessible.name: pill.text
    Accessible.checkable: pill.toggleable
    Accessible.checked: pill.toggleable && pill.selected

    function confirm() {
        confirmed = true
        confirmTimer.restart()
    }

    TesseraPalette { id: theme }

    Timer {
        id: confirmTimer
        interval: 1500
        onTriggered: pill.confirmed = false
    }

    contentItem: Item {
        implicitWidth: contentRow.implicitWidth
        implicitHeight: contentRow.implicitHeight

        Row {
            id: contentRow
            anchors.centerIn: parent
            spacing: theme.spaceS

            Icon {
                id: icon
                visible: pill.iconName.length > 0
                anchors.verticalCenter: parent.verticalCenter
                name: pill.confirmed ? "check" : pill.iconName
                color: pill.selected ? theme.highlightedText : pill.confirmed ? theme.synced : pill.enabled ? pill.tint : theme.placeholderText
                size: 14
            }
            Label {
                width: Math.min(implicitWidth, pill.textLimit)
                text: pill.text
                color: pill.selected ? theme.highlightedText : pill.enabled ? theme.windowText : theme.placeholderText
                font.pixelSize: theme.fontSmall
                font.weight: pill.selected ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
            }
        }
    }

    background: Rectangle {
        radius: height / 2
        color: pill.selected ? (pill.hovered ? Qt.lighter(theme.highlight, 1.08) : theme.highlight)
            : pill.pressed ? theme.mid
            : pill.hovered ? theme.midlight : theme.button
        border.width: pill.visualFocus ? 2 : 1
        border.color: pill.visualFocus && pill.selected ? theme.highlightedText : pill.visualFocus || pill.selected ? theme.highlight : theme.mid
    }
}
