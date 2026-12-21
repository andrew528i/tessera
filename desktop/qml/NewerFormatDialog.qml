import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: newerFormatDialog
    required property var main
    objectName: "newerFormatDialog"
    visible: main.newerFormatOpen
    title: qsTr("Update Tessera")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 380
    contentItem: ColumnLayout {
        spacing: theme.spaceL
        Label {
            objectName: "newerFormatHelp"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Another device has a newer version, so some things are hidden here.")
            color: theme.windowText
            font.pixelSize: theme.fontSmall
        }
        RowLayout {
            spacing: theme.spaceM
            Item { Layout.fillWidth: true }
            OverlayButton { objectName: "newerFormatLater"; text: qsTr("Not now"); onClicked: main.newerFormatOpen = false }
            OverlayButton { objectName: "newerFormatUpdate"; variant: "primary"; text: qsTr("Update"); onClicked: { main.newerFormatOpen = false; main.api.openUrl(main.updateUrl) } }
        }
    }
    onClosed: main.newerFormatOpen = false

    TesseraPalette { id: theme }
}
