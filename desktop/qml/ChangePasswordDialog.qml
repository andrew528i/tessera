import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: changePasswordDialog
    required property var main
    property bool busy: false
    readonly property bool keepPassword: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0
    readonly property string reason: changeCurrent.text.length === 0 ? qsTr("Enter your current master password")
        : !keepPassword && changeNew.text.length === 0 ? qsTr("Enter a new master password")
        : !keepPassword && changeNew.text.length < 8 ? qsTr("The master password needs at least 8 characters")
        : !keepPassword && changeNew.text !== changeRepeat.text ? qsTr("The passwords do not match")
        : main.changeHiddenOpen && changeHidden.text.length === 0 ? qsTr("Enter a hidden password")
        : main.changeHiddenOpen && changeHidden.text.length < 8 ? qsTr("The hidden password needs at least 8 characters")
        : main.changeHiddenOpen && changeHidden.text !== changeHiddenRepeat.text ? qsTr("The passwords do not match")
        : main.changeHiddenOpen && (changeHidden.text === changeCurrent.text || changeHidden.text === changeNew.text) ? qsTr("The hidden password must be different from the ordinary one")
        : ""
    function clearFields() {
        changeCurrent.text = ""
        changeNew.text = ""
        changeRepeat.text = ""
        changeHidden.text = ""
        changeHiddenRepeat.text = ""
    }
    objectName: "changePasswordDialog"
    visible: main.changePasswordOpen
    title: qsTr("Change master password")
    acceptText: busy ? (keepPassword ? qsTr("Creating…") : qsTr("Changing…")) : (keepPassword ? qsTr("Create") : qsTr("Change password"))
    rejectText: qsTr("Cancel")
    acceptObjectName: "changePasswordAccept"
    rejectObjectName: "changePasswordCancel"
    acceptEnabled: !busy && reason.length === 0
    acceptHint: reason
    error: main.lastError
    closeOnAccept: false
    onAcceptRequested: {
        if (busy || reason.length > 0) {
            return
        }
        busy = true
        main.lastError = ""
        main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text, main.changeHiddenOpen ? changeHidden.text : "", main.changeHiddenOpen ? changeHiddenRepeat.text : "")
    }
    onClosed: {
        busy = false
        main.changePasswordOpen = false
        main.changeHiddenOpen = false
        main.lastError = ""
        clearFields()
    }

    Connections {
        target: changePasswordDialog.main
        ignoreUnknownSignals: true
        function onLastErrorChanged() { if (changePasswordDialog.main.lastError.length > 0) changePasswordDialog.busy = false }
    }

    TesseraPalette { id: theme }

    LabeledField { id: changeCurrent; objectName: "changeCurrent"; label: qsTr("Current password"); secret: true }
    LabeledField { id: changeNew; objectName: "changeNew"; label: qsTr("New password (at least 8 characters)"); secret: true; error: text.length > 0 && text.length < 8 ? qsTr("The master password needs at least 8 characters") : "" }
    LabeledField { id: changeRepeat; objectName: "changeRepeat"; label: qsTr("Repeat the new password"); secret: true; error: text.length > 0 && text !== changeNew.text && !changePasswordDialog.keepPassword ? qsTr("The passwords do not match") : "" }
    OverlayButton { objectName: "changeHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Create a hidden space"); onClicked: main.changeHiddenOpen = !main.changeHiddenOpen }
    Label { objectName: "changeKeepHint"; visible: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Leave the new password empty to keep the current one."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    LabeledField { visible: main.changeHiddenOpen; id: changeHidden; objectName: "changeHidden"; label: qsTr("Hidden password (at least 8 characters)"); secret: true; error: text.length > 0 && text.length < 8 ? qsTr("The hidden password needs at least 8 characters") : (text.length > 0 && (text === changeCurrent.text || text === changeNew.text) ? qsTr("The hidden password must be different from the ordinary one") : "") }
    LabeledField { visible: main.changeHiddenOpen; id: changeHiddenRepeat; objectName: "changeHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true; error: text.length > 0 && text !== changeHidden.text ? qsTr("The passwords do not match") : "" }
    Label { Layout.fillWidth: true; visible: !changePasswordDialog.keepPassword; wrapMode: Text.WordWrap; text: qsTr("Every device needs the new password before it can open the vault again."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
}
