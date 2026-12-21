import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: empty
    property string title: ""
    property string text: ""
    property string actionText: ""
    property string actionObjectName: ""
    property string secondaryText: ""
    property string secondaryObjectName: ""
    property string titleObjectName: ""
    signal actionTriggered()
    signal secondaryTriggered()

    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight + 2 * theme.spaceHuge

    TesseraPalette { id: theme }

    ColumnLayout {
        id: column
        anchors.centerIn: parent
        width: Math.min(parent.width - 2 * theme.spaceXxl, 420)
        spacing: theme.spaceM

        Label {
            objectName: empty.titleObjectName
            Layout.fillWidth: true
            visible: text.length > 0
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: empty.title
            color: theme.windowText
            font.pixelSize: theme.fontLarge
            font.weight: Font.DemiBold
        }
        Label {
            Layout.fillWidth: true
            visible: text.length > 0
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: empty.text
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: theme.spaceXs
            visible: empty.actionText.length > 0 || empty.secondaryText.length > 0
            spacing: theme.spaceM
            OverlayButton {
                objectName: empty.actionObjectName
                visible: empty.actionText.length > 0
                variant: "primary"
                text: empty.actionText
                onClicked: empty.actionTriggered()
            }
            OverlayButton {
                objectName: empty.secondaryObjectName
                visible: empty.secondaryText.length > 0
                text: empty.secondaryText
                onClicked: empty.secondaryTriggered()
            }
        }
    }
}
