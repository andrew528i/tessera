import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: duplicateDialog
    required property var main
    visible: main.duplicateOpen
    title: qsTr("This entry already exists")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 380
    contentItem: ColumnLayout {
        spacing: theme.spaceL
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: main.duplicateMessage.length > 0 ? main.duplicateMessage : qsTr("An entry with these values already exists in the vault.")
            color: theme.windowText
            font.pixelSize: theme.fontSmall
        }
        RowLayout {
            spacing: theme.spaceM
            Item { Layout.fillWidth: true }
            OverlayButton { objectName: "duplicateKeepEditing"; text: qsTr("Keep editing"); onClicked: { main.duplicateOpen = false } }
            OverlayButton { objectName: "duplicateOpenSaved"; variant: "primary"; text: qsTr("Open saved"); onClicked: main.openDuplicateSaved() }
        }
    }
    onClosed: main.duplicateOpen = false

    TesseraPalette { id: theme }
}
