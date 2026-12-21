import QtQuick
import QtQuick.Controls.Basic

Dialog {
    id: restoreVersionConfirm
    required property var main
    parent: Overlay.overlay
    property var version: null
    title: qsTr("Restore this version")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 360
    standardButtons: Dialog.Ok | Dialog.Cancel
    contentItem: Label {
        text: qsTr("Restore this version? The current values stay in the history.")
        color: theme.windowText
        font.pixelSize: theme.fontSmall
        wrapMode: Text.WordWrap
    }
    onAccepted: main.restoreVersion(version)

    TesseraPalette { id: theme }
}
