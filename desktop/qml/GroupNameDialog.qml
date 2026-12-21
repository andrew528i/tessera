import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: groupDialog
    required property var main
    parent: Overlay.overlay
    visible: main.groupDialogOpen
    title: main.groupDialogTitle
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 320
    contentItem: ColumnLayout {
        spacing: theme.spaceM
        LabeledField { id: groupDialogField; objectName: "groupDialogField"; label: qsTr("Group name"); text: main.groupDialogName; onEdited: text => main.groupDialogName = text }
    }
    standardButtons: Dialog.Ok | Dialog.Cancel
    onAccepted: main.submitGroupDialog()

    TesseraPalette { id: theme }
}
