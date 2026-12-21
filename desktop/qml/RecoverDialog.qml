import QtQuick

AppDialog {
    id: recoverDialog
    required property var main
    property alias password: recoverPassword.text
    visible: main.recoverOpen
    title: qsTr("Recover changes")
    message: qsTr("The master password was changed on two devices at the same moment. Some changes on this computer were saved under the other password. Enter it once to bring them back.")
    error: main.throttleSeconds > 0 ? main.throttleMessage : main.recoverError
    acceptText: qsTr("Recover")
    acceptEnabled: recoverPassword.text.length > 0 && main.throttleSeconds === 0
    acceptHint: main.throttleSeconds > 0 ? "" : qsTr("Enter the other master password to recover.")
    rejectText: qsTr("Later")
    acceptObjectName: "recoverSubmit"
    rejectObjectName: "recoverLater"
    closeOnAccept: false
    onAcceptRequested: main.submitRecovery()
    onClosed: { main.recoverOpen = false; recoverPassword.text = ""; main.recoverError = "" }

    LabeledField { id: recoverPassword; objectName: "recoverPassword"; label: qsTr("The other master password"); secret: true }
}
