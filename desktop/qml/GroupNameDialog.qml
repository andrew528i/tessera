import QtQuick

AppDialog {
    id: groupDialog
    required property var main
    visible: main.groupDialogOpen
    title: main.groupDialogTitle
    acceptText: main.groupDialogEdit ? qsTr("Rename") : qsTr("Create")
    rejectText: qsTr("Cancel")
    acceptObjectName: "groupDialogAccept"
    rejectObjectName: "groupDialogCancel"
    onAccepted: main.submitGroupDialog()

    LabeledField { id: groupDialogField; objectName: "groupDialogField"; label: qsTr("Group name"); text: main.groupDialogName; onEdited: text => main.groupDialogName = text }
}
