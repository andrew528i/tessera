import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: changePasswordDialog
    required property var main
    property bool busy: false
    readonly property bool keepPassword: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0
    readonly property bool wrongCurrent: main.changePasswordWrongCurrent
    readonly property string reason: changeCurrent.text.length === 0 ? qsTr("Enter your current master password")
        : !keepPassword && changeNew.text.length === 0 ? qsTr("Enter a new master password")
        : !keepPassword && changeRepeat.text.length === 0 ? qsTr("Repeat the new password")
        : main.changeHiddenOpen && changeHidden.text.length === 0 ? qsTr("Enter a hidden password")
        : main.changeHiddenOpen && changeHiddenRepeat.text.length === 0 ? qsTr("Repeat the hidden password")
        : ""
    readonly property bool hiddenIssue: main.changeHiddenOpen && (changeHidden.issue.length > 0 || changeHiddenRepeat.issue.length > 0)
    readonly property bool fieldIssue: changeNew.issue.length > 0 || changeRepeat.issue.length > 0 || hiddenIssue
    function clearFields() {
        changeCurrent.text = ""
        changeNew.text = ""
        changeRepeat.text = ""
        changeHidden.text = ""
        changeHiddenRepeat.text = ""
    }
    function resetForm() {
        busy = false
        main.changePasswordOpen = false
        main.changeHiddenOpen = false
        main.changePasswordWrongCurrent = false
        main.lastError = ""
        clearFields()
    }
    objectName: "changePasswordDialog"
    visible: main.changePasswordOpen
    title: qsTr("Change master password")
    acceptText: busy ? (keepPassword ? qsTr("Creating…") : qsTr("Changing…")) : (keepPassword ? qsTr("Create") : qsTr("Change password"))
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
        main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text, main.changeHiddenOpen ? changeHidden.text : "", main.changeHiddenOpen ? changeHiddenRepeat.text : "")
    }
    onClosed: resetForm()

    Connections {
        target: changePasswordDialog.main
        ignoreUnknownSignals: true
        function onLastErrorChanged() { if (changePasswordDialog.main.lastError.length > 0) changePasswordDialog.busy = false }
        function onLoadingChanged() { if (!changePasswordDialog.main.loading) changePasswordDialog.busy = false }
        function onThrottleSecondsChanged() { if (changePasswordDialog.main.throttleSeconds > 0) changePasswordDialog.busy = false }
    }

    TesseraPalette { id: theme }

    LabeledField { id: changeCurrent; objectName: "changeCurrent"; label: qsTr("Current password"); secret: true; error: changePasswordDialog.wrongCurrent ? changePasswordDialog.main.lastError : ""; onEdited: { if (changePasswordDialog.main.lastError.length > 0) changePasswordDialog.main.lastError = ""; changePasswordDialog.main.changePasswordWrongCurrent = false } }
    LabeledField { id: changeNew; objectName: "changeNew"; label: qsTr("New password (at least 8 characters)"); secret: true; issue: !changePasswordDialog.keepPassword && text.length > 0 && text.length < 8 ? qsTr("The master password needs at least 8 characters") : "" }
    LabeledField { id: changeRepeat; objectName: "changeRepeat"; label: qsTr("Repeat the new password"); secret: true; issue: text.length > 0 && text !== changeNew.text && !changePasswordDialog.keepPassword ? qsTr("The passwords do not match") : "" }
    OverlayButton { objectName: "changeHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Create a hidden space"); onClicked: main.changeHiddenOpen = !main.changeHiddenOpen }
    Label { objectName: "changeKeepHint"; visible: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Leave the new password empty to keep the current one."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    LabeledField { visible: main.changeHiddenOpen; id: changeHidden; objectName: "changeHidden"; label: qsTr("Hidden password (at least 8 characters)"); secret: true; issue: text.length > 0 && text.length < 8 ? qsTr("The hidden password needs at least 8 characters") : (text.length > 0 && (text === changeCurrent.text || text === changeNew.text) ? qsTr("The hidden password must be different from the ordinary one") : "") }
    LabeledField { visible: main.changeHiddenOpen; id: changeHiddenRepeat; objectName: "changeHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true; issue: text.length > 0 && text !== changeHidden.text ? qsTr("The passwords do not match") : "" }
    Label { Layout.fillWidth: true; visible: !changePasswordDialog.keepPassword; wrapMode: Text.WordWrap; text: qsTr("Every device needs the new password before it can open the vault again."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    Label { objectName: "changePasswordThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: theme.fontSmall }
}
