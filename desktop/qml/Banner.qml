import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: banner
    property string text: ""
    property bool error: false
    property string actionText: ""
    property string textObjectName: ""
    property string actionObjectName: ""
    readonly property alias hovered: hover.hovered
    signal actionTriggered()
    signal closeRequested()

    visible: text.length > 0
    implicitHeight: visible ? row.implicitHeight + 2 * theme.spaceXxs : 0
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: error ? Qt.rgba(theme.danger.r, theme.danger.g, theme.danger.b, 0.4) : theme.mid
    Accessible.role: Accessible.AlertMessage
    Accessible.name: text

    TesseraPalette { id: theme }

    HoverHandler { id: hover }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.AllButtons
        onWheel: wheel => wheel.accepted = true
    }

    RowLayout {
        id: row
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: theme.spaceL
        anchors.rightMargin: theme.spaceXs
        spacing: theme.spaceXs

        Label {
            objectName: banner.textObjectName
            Layout.fillWidth: true
            Layout.topMargin: theme.spaceXs
            Layout.bottomMargin: theme.spaceXs
            text: banner.text
            color: banner.error ? theme.danger : theme.windowText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
            maximumLineCount: 3
            elide: Text.ElideRight
        }
        OverlayButton {
            objectName: banner.actionObjectName
            visible: banner.actionText.length > 0
            variant: "quiet"
            compact: true
            Layout.preferredHeight: theme.controlHeightSmall
            text: banner.actionText
            onClicked: banner.actionTriggered()
        }
        OverlayButton {
            objectName: banner.textObjectName.length > 0 ? banner.textObjectName + "Close" : ""
            variant: "quiet"
            compact: true
            iconName: "close"
            iconSize: 12
            Layout.preferredWidth: theme.controlHeightSmall
            Layout.preferredHeight: theme.controlHeightSmall
            onClicked: banner.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Close")
        }
    }
}
