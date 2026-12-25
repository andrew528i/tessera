import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

RowLayout {
    id: header
    property string title: ""
    property string titleObjectName: ""
    property bool back: false
    property string backObjectName: ""
    property bool backEnabled: true
    default property alias actions: actionRow.data
    signal backRequested()
    Layout.fillWidth: true
    Layout.preferredHeight: theme.controlHeight
    Layout.minimumHeight: theme.controlHeight
    spacing: theme.spaceL

    TesseraPalette { id: theme }

    OverlayButton {
        objectName: header.backObjectName
        visible: header.back
        enabled: header.backEnabled
        iconName: "back"
        Layout.preferredWidth: 40
        Accessible.name: qsTr("Back")
        hint: qsTr("Back")
        onClicked: header.backRequested()
    }
    Label {
        objectName: header.titleObjectName
        Layout.fillWidth: true
        text: header.title
        color: theme.windowText
        font.pixelSize: theme.fontTitle
        font.weight: Font.DemiBold
        elide: Text.ElideRight
    }
    RowLayout {
        id: actionRow
        spacing: theme.spaceM
    }
}
