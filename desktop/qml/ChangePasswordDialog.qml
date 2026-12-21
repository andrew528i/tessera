import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: changePasswordDialog
    required property var main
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
    acceptText: qsTr("Change password")
    rejectText: qsTr("Cancel")
    acceptObjectName: "changePasswordAccept"
    rejectObjectName: "changePasswordCancel"
    acceptEnabled: main.throttleSeconds === 0
    onAccepted: main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text, main.changeHiddenOpen ? changeHidden.text : "", main.changeHiddenOpen ? changeHiddenRepeat.text : "")
    onClosed: { main.changePasswordOpen = false; main.changeHiddenOpen = false; clearFields() }

    TesseraPalette { id: theme }

    LabeledField { id: changeCurrent; objectName: "changeCurrent"; label: qsTr("Current password"); secret: true }
    LabeledField { id: changeNew; objectName: "changeNew"; label: qsTr("New password (at least 8 characters)"); secret: true }
    LabeledField { id: changeRepeat; objectName: "changeRepeat"; label: qsTr("Repeat the new password"); secret: true }
    OverlayButton { objectName: "changeHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Create a hidden space"); onClicked: main.changeHiddenOpen = !main.changeHiddenOpen }
    Label { objectName: "changeKeepHint"; visible: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Leave the new password empty to keep the current one."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    LabeledField { visible: main.changeHiddenOpen; id: changeHidden; objectName: "changeHidden"; label: qsTr("Hidden password (at least 8 characters)"); secret: true }
    LabeledField { visible: main.changeHiddenOpen; id: changeHiddenRepeat; objectName: "changeHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true }
    Label { objectName: "changePasswordThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: theme.fontSmall }
}
