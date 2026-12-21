import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: trashView
    required property var main
    readonly property string loadError: main.screenErrors["trash"] || ""
    readonly property bool loading: loadError.length === 0 && (main.trashLoading || main.screenLoaded["trash"] !== true)
    readonly property bool loaded: !loading && loadError.length === 0
    readonly property bool empty: loaded && main.trash.length === 0
    readonly property bool hasItems: loaded && main.trash.length > 0
    TesseraPalette { id: theme }

    Connections {
        target: trashView.main
        function onTrashChanged() {
            if (trashView.visible && !emptyTrashDialog.opened && !purgeDialog.opened) {
                trashList.forceActiveFocus()
            }
        }
    }

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.spaceM
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            Label { text: qsTr("Trash"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold; Layout.fillWidth: true }
            OverlayButton { objectName: "emptyTrashButton"; visible: trashView.hasItems; variant: "dangerQuiet"; iconName: "trash"; text: qsTr("Empty trash"); onClicked: { main.emptyTrashOpen = true; emptyTrashDialog.open() } }
        }
        Label { visible: trashView.hasItems; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Items stay in the trash for 30 days"); color: theme.placeholderText; font.pixelSize: theme.fontCaption }

        Item {
            objectName: "trashLoading"
            visible: trashView.loading
            Layout.fillWidth: true
            Layout.fillHeight: true
            Column {
                anchors.centerIn: parent
                spacing: theme.spaceM
                TesseraBusyIndicator { anchors.horizontalCenter: parent.horizontalCenter; running: trashView.loading }
                Label { anchors.horizontalCenter: parent.horizontalCenter; text: qsTr("Loading…"); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
            }
        }
        EmptyState {
            objectName: "trashError"
            visible: trashView.loadError.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            iconName: "alert"
            iconColor: theme.warning
            title: qsTr("Could not load")
            text: trashView.loadError
            actionText: qsTr("Try again")
            actionObjectName: "trashRetry"
            onActionTriggered: trashView.main.openSection("trash")
        }
        EmptyState {
            objectName: "trashEmpty"
            visible: trashView.empty
            Layout.fillWidth: true
            Layout.fillHeight: true
            iconName: "trash"
            title: qsTr("The trash is empty")
            text: qsTr("Items stay in the trash for 30 days")
        }
        ListView {
            id: trashList
            objectName: "trashList"
            activeFocusOnTab: true
            visible: trashView.hasItems
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            ScrollBar.vertical: TesseraScrollBar {}
            spacing: theme.spaceM
            model: main.trash
            delegate: Rectangle {
                required property var modelData
                required property int index
                objectName: "trashRow:" + modelData.title
                width: trashList.width
                height: cardColumn.implicitHeight + 2 * theme.spaceXl
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid
                ColumnLayout {
                    id: cardColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: theme.spaceXl
                    spacing: theme.spaceM
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: theme.spaceM
                        EntryIcon {
                            Layout.preferredWidth: 32
                            Layout.preferredHeight: 32
                            title: modelData.title
                            source: modelData.icon || ""
                            size: 32
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs
                            Label { Layout.fillWidth: true; text: modelData.title; color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold; elide: Text.ElideRight }
                            Label { Layout.fillWidth: true; elide: Text.ElideRight; text: qsTr("Deleted %1").arg(main.timeAgo(modelData.trashed)); color: theme.placeholderText; font.pixelSize: theme.fontCaption }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: theme.spaceS
                        Item { Layout.fillWidth: true; Layout.minimumWidth: 0 }
                        OverlayButton { objectName: "restoreTrash:" + modelData.title; compact: true; variant: "quiet"; text: qsTr("Restore"); onClicked: main.restoreTrash(modelData.path) }
                        OverlayButton { objectName: "purgeTrash:" + modelData.title; compact: true; variant: "dangerQuiet"; text: qsTr("Delete forever"); onClicked: { main.purgePath = modelData.path; purgeDialog.open() } }
                    }
                }
            }
        }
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
