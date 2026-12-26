import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: changePasswordDialog
    required property var main
    property bool busy: false
    readonly property bool wrongCurrent: main.changePasswordWrongCurrent
    readonly property string reason: changeCurrent.text.length === 0 ? qsTr("Enter your current master password")
        : changeNew.text.length === 0 ? qsTr("Enter a new master password")
        : changeRepeat.text.length === 0 ? qsTr("Repeat the new password")
        : ""
    readonly property bool fieldIssue: changeNew.issue.length > 0 || changeRepeat.issue.length > 0
    function clearFields() {
        changeCurrent.text = ""
        changeNew.text = ""
        changeRepeat.text = ""
    }
    function resetForm() {
        busy = false
        main.changePasswordOpen = false
        main.changePasswordWrongCurrent = false
        main.lastError = ""
        clearFields()
    }
    objectName: "changePasswordDialog"
    visible: main.changePasswordOpen
    title: qsTr("Change master password")
    acceptText: busy ? qsTr("Changing…") : qsTr("Change password")
    rejectText: qsTr("Cancel")
    acceptObjectName: "changePasswordAccept"
    rejectObjectName: "changePasswordCancel"
    acceptEnabled: !busy && reason.length === 0 && !fieldIssue && main.throttleSeconds === 0
    acceptHint: reason
    error: wrongCurrent || main.throttleSeconds > 0 ? "" : main.lastError
    closeOnAccept: false
    onOpened: busy = false
    onAcceptRequested: {
        if (!acceptEnabled) {
            return
        }
        busy = true
        main.lastError = ""
        main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text)
    }
    onClosed: resetForm()
    onWrongCurrentChanged: {
        if (wrongCurrent) {
            changeCurrent.field.forceActiveFocus()
            changeCurrent.field.selectAll()
        }
    }

    Connections {
        target: changePasswordDialog.main
        ignoreUnknownSignals: true
        function onLastErrorChanged() { if (changePasswordDialog.main.lastError.length > 0) changePasswordDialog.busy = false }
        function onLoadingChanged() { if (!changePasswordDialog.main.loading) changePasswordDialog.busy = false }
        function onThrottleSecondsChanged() { if (changePasswordDialog.main.throttleSeconds > 0) changePasswordDialog.busy = false }
    }

    TesseraPalette { id: theme }

    LabeledField { id: changeCurrent; objectName: "changeCurrent"; label: qsTr("Current password"); secret: true; onAccepted: changeNew.field.forceActiveFocus(); error: changePasswordDialog.wrongCurrent ? changePasswordDialog.main.lastError : ""; onEdited: { if (changePasswordDialog.main.lastError.length > 0) changePasswordDialog.main.lastError = ""; changePasswordDialog.main.changePasswordWrongCurrent = false } }
    LabeledField { id: changeNew; reservedLines: 1; objectName: "changeNew"; label: qsTr("New password (at least 8 characters)"); secret: true; onAccepted: changeRepeat.field.forceActiveFocus(); issue: text.length > 0 && text.length < 8 ? qsTr("The master password needs at least 8 characters") : "" }
    LabeledField { id: changeRepeat; reservedLines: 1; objectName: "changeRepeat"; label: qsTr("Repeat the new password"); secret: true; issue: text.length > 0 && text !== changeNew.text ? qsTr("The passwords do not match") : "" }
    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Every device needs the new password before it can open the vault again."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    Label { objectName: "changePasswordThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: theme.fontSmall }
}
