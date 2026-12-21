import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: trashView
    required property var main
    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.spaceL
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            Label { text: qsTr("Trash"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold; Layout.fillWidth: true }
            OverlayButton { objectName: "emptyTrashButton"; visible: main.trash.length > 0; variant: "danger"; text: qsTr("Empty trash"); onClicked: { main.emptyTrashOpen = true; emptyTrashDialog.open() } }
        }
        Label { visible: main.trash.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Items stay in the trash for 30 days"); color: theme.placeholderText; font.pixelSize: theme.fontCaption }
        Rectangle {
            visible: main.trash.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(main.trash.length * 56, Math.max(0, trashView.height - 64))
            onHeightChanged: trashList.forceLayout()
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.mid
            clip: true
            ListView {
                id: trashList
                objectName: "trashList"
                anchors.fill: parent
                clip: true
                spacing: 0
                model: main.trash
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    objectName: "trashRow:" + modelData.title
                    width: trashList.width
                    height: 56
                    color: "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: theme.spaceXl
                        anchors.rightMargin: theme.spaceM
                        spacing: theme.spaceM
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs
                            Label { Layout.fillWidth: true; text: modelData.title; color: theme.windowText; font.pixelSize: theme.fontBody; elide: Text.ElideRight }
                            Label { Layout.fillWidth: true; elide: Text.ElideRight; text: qsTr("Deleted %1").arg(main.timeAgo(modelData.trashed)); color: theme.placeholderText; font.pixelSize: theme.fontCaption }
                        }
                        OverlayButton { objectName: "restoreTrash:" + modelData.title; fontSize: 11; text: qsTr("Restore"); onClicked: main.restoreTrash(modelData.path) }
                        OverlayButton { objectName: "purgeTrash:" + modelData.title; fontSize: 11; variant: "danger"; text: qsTr("Delete forever"); onClicked: { main.purgePath = modelData.path; purgeDialog.open() } }
                    }
                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.leftMargin: theme.spaceXl
                        anchors.rightMargin: theme.spaceXl
                        height: 1
                        color: theme.mid
                        visible: index < main.trash.length - 1
                    }
                }
            }
        }
    }
    Label {
        visible: main.trash.length === 0
        anchors.centerIn: parent
        text: qsTr("The trash is empty")
        color: theme.placeholderText
        font.pixelSize: theme.fontBody
    }

    EmptyTrashDialog {
        id: emptyTrashDialog
        main: trashView.main
    }

    PurgeDialog {
        id: purgeDialog
        main: trashView.main
    }
}
