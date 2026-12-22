import QtQuick

AppDialog {
    id: groupDialog
    required property var main
    objectName: "groupNameDialog"
    visible: main.groupDialogOpen
    title: main.groupDialogTitle
    acceptText: main.groupDialogEdit ? qsTr("Rename") : qsTr("Create")
    rejectText: qsTr("Cancel")
    acceptObjectName: "groupDialogAccept"
    rejectObjectName: "groupDialogCancel"
    acceptEnabled: main.groupDialogName.trim().length > 0
    acceptHint: qsTr("Enter a name for the group.")
    error: main.groupDialogError
    closeOnAccept: false
    onAcceptRequested: if (main.submitGroupDialog()) close()
    onClosed: { main.groupDialogOpen = false; main.groupDialogError = "" }

    LabeledField { id: groupDialogField; objectName: "groupDialogField"; label: qsTr("Group name"); text: main.groupDialogName; onEdited: text => main.groupDialogName = text }
}
