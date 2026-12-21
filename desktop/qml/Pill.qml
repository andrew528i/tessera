import QtQuick
import QtQuick.Controls.Basic

AbstractButton {
    id: pill
    property bool selected: false
    property string iconName: ""
    property color tint: theme.highlight

    implicitWidth: contentItem.implicitWidth + 2 * theme.spaceXl
    implicitHeight: theme.controlHeightCompact
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.role: Accessible.Button
    Accessible.name: pill.text
    Accessible.checkable: true
    Accessible.checked: pill.selected

    TesseraPalette { id: theme }

    contentItem: Item {
        implicitWidth: contentRow.implicitWidth
        implicitHeight: contentRow.implicitHeight

        Row {
            id: contentRow
            anchors.centerIn: parent
            spacing: theme.spaceS

            Icon {
                visible: pill.iconName.length > 0
                anchors.verticalCenter: parent.verticalCenter
                name: pill.iconName
                color: pill.selected ? theme.highlightedText : pill.enabled ? pill.tint : theme.placeholderText
                size: 14
            }
            Label {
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
        border.width: pill.activeFocus ? 2 : 1
        border.color: pill.activeFocus && pill.selected ? theme.highlightedText : pill.activeFocus || pill.selected ? theme.highlight : theme.mid
    }
}
