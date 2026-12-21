import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

OverlayButton {
    id: actionRow
    property string value: ""
    property string trailing: "›"
    Layout.fillWidth: true
    Layout.preferredHeight: 44
    implicitHeight: 44
    padding: 0
    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0
    variant: "quiet"
    background: Rectangle {
        radius: 0
        color: actionRow.activeFocus ? theme.selection : actionRow.hovered ? theme.midlight : "transparent"
    }
    contentItem: Item {
        implicitHeight: 44
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: theme.spaceXl
            anchors.rightMargin: theme.spaceXl
            spacing: theme.spaceS
            Label {
                Layout.fillWidth: true
                Layout.minimumWidth: 80
                Layout.alignment: Qt.AlignVCenter
                text: actionRow.text
                color: theme.windowText
                font.pixelSize: theme.fontBody
                elide: Text.ElideRight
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

    TesseraPalette { id: theme }
}
