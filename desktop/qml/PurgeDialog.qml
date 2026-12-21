import QtQuick
import QtQuick.Controls.Basic

Dialog {
    id: purgeDialog
    required property var main
    parent: Overlay.overlay
    visible: main.purgePath.length > 0
    title: qsTr("Delete forever?")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 360
    contentItem: Label { text: qsTr("This entry cannot be restored."); color: theme.windowText; font.pixelSize: theme.fontSmall; wrapMode: Text.WordWrap }
    standardButtons: Dialog.Ok | Dialog.Cancel
    onAccepted: main.api.purgeEntry(main.purgePath)
    onClosed: main.purgePath = ""

    TesseraPalette { id: theme }
}
