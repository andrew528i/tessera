import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

OverlayButton {
    id: actionRow
    property string value: ""
    property string subtitle: ""
    property string iconName: ""
    property string trailing: "›"
    property color labelColor: theme.windowText
    property color subtitleColor: theme.placeholderText
    Layout.fillWidth: true
    Layout.preferredHeight: implicitHeight
    implicitHeight: Math.max(44, rowTexts.implicitHeight + 2 * theme.rowPaddingV)
    padding: 0
    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0
    variant: "quiet"
    background: Rectangle {
        radius: theme.radiusM
        border.width: actionRow.activeFocus && theme.keyboard ? 2 : 0
        border.color: theme.highlight
        color: actionRow.activeFocus && theme.keyboard ? theme.selection : actionRow.hovered ? theme.midlight : "transparent"
    }
    contentItem: Item {
        implicitHeight: actionRow.implicitHeight
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: theme.spaceXl
            anchors.rightMargin: theme.spaceXl
            spacing: theme.spaceXl
            Icon {
                visible: actionRow.iconName.length > 0
                name: actionRow.iconName
                color: theme.placeholderText
                size: 16
                Layout.alignment: Qt.AlignVCenter
            }
            ColumnLayout {
                id: rowTexts
                Layout.fillWidth: true
                Layout.minimumWidth: 80
                Layout.alignment: Qt.AlignVCenter
                spacing: theme.spaceXxs
                Label {
                    Layout.fillWidth: true
                    text: actionRow.text
                    color: actionRow.labelColor
                    font.pixelSize: theme.fontBody
                    elide: Text.ElideRight
                }
                Label {
                    Layout.fillWidth: true
                    visible: actionRow.subtitle.length > 0
                    text: actionRow.subtitle
                    color: actionRow.subtitleColor
                    font.pixelSize: theme.fontSmall
                    elide: Text.ElideRight
                }
            }
            Label {
                Layout.alignment: Qt.AlignVCenter
                Layout.maximumWidth: Math.max(80, actionRow.width * 0.4)
                visible: actionRow.value.length > 0
                text: actionRow.value
                color: theme.placeholderText
                font.pixelSize: theme.fontBody
                elide: Text.ElideRight
            }
            Label {
                Layout.alignment: Qt.AlignVCenter
                visible: actionRow.trailing.length > 0
                text: actionRow.trailing
                color: theme.placeholderText
                font.pixelSize: theme.fontLarge
            }
        }
    }
    Accessible.name: actionRow.text
    Accessible.description: actionRow.subtitle

    TesseraPalette { id: theme }
}
