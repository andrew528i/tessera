import QtQuick
import QtQuick.Controls.Basic

Dialog {
    id: emptyTrashDialog
    required property var main
    parent: Overlay.overlay
    visible: main.emptyTrashOpen
    title: qsTr("Empty the trash?")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 360
    contentItem: Label { text: qsTr("Everything in the trash is deleted forever."); color: theme.windowText; font.pixelSize: theme.fontSmall; wrapMode: Text.WordWrap }
    standardButtons: Dialog.Ok | Dialog.Cancel
    onAccepted: main.api.emptyTrash(JSON.stringify(main.trash.map(entry => entry.path)))
    onClosed: main.emptyTrashOpen = false

    TesseraPalette { id: theme }
}
