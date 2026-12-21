import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: welcomeRoot
    required property var main
    property bool createHidden: false
    function goto(mode) { main.welcomeMode = mode; main.wizardError = ""; createHidden = false }
    function clearPasswords() {
        createPassword.text = ""
        createRepeat.text = ""
        createHiddenPassword.text = ""
        createHiddenRepeat.text = ""
        joinPassword.text = ""
        createHidden = false
    }
    function submitCreate() { main.api.initVault(createPassword.field.text, createRepeat.field.text, createName.field.text, main.welcomeImport, createHidden ? createHiddenPassword.field.text : "", createHidden ? createHiddenRepeat.field.text : "") }
    function submitJoin() { main.api.joinVault(joinLink.field.text, joinPassword.field.text, joinName.field.text) }

    TesseraPalette { id: theme }

    ColumnLayout {
        objectName: "welcomeChoices"
        anchors.centerIn: parent
        width: Math.min(600, parent.width)
        spacing: theme.spaceL
        visible: main.welcomeMode === "choices"
        Mark {
            objectName: "welcomeMark"
            Layout.alignment: Qt.AlignHCenter
            size: 56
        }
        Label {
            objectName: "welcomeTitle"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Tessera")
            color: theme.windowText
            font.pixelSize: theme.fontDisplay
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "welcomeSubtitle"
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: qsTr("Your passwords live encrypted on your own devices and sync between them directly")
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
        Item { Layout.preferredHeight: 10 }
        OverlayButton {
            objectName: "welcomeCreateButton"
            variant: "primary"
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 260
            Layout.preferredHeight: 36
            text: qsTr("Create a new vault")
            onClicked: { main.welcomeImport = false; parent.parent.goto("create") }
        }
        OverlayButton {
            objectName: "welcomeImportButton"
            variant: "quiet"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Moving from another password manager?")
            onClicked: { main.welcomeImport = true; parent.parent.goto("create") }
        }
        OverlayButton {
            objectName: "welcomeJoinButton"
            variant: "quiet"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("I already use Tessera on another device")
            onClicked: { main.welcomeImport = false; parent.parent.goto("join") }
        }
    }
    ColumnLayout {
        objectName: "welcomeCreate"
        anchors.centerIn: parent
        width: Math.min(420, parent.width)
        spacing: theme.spaceL
        visible: main.welcomeMode === "create"
        Label { text: qsTr("Create a new vault"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        LabeledField { id: createPassword; objectName: "createPassword"; label: qsTr("Master password (at least 8 characters)"); secret: true; echo: false }
        LabeledField { id: createRepeat; objectName: "createRepeat"; label: qsTr("Repeat the password"); secret: true }
        LabeledField { id: createName; objectName: "createName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name") }
        OverlayButton { objectName: "createHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Add a hidden space (optional)"); onClicked: welcomeRoot.createHidden = !welcomeRoot.createHidden }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenPassword; objectName: "createHiddenPassword"; label: qsTr("Hidden password (at least 8 characters)"); secret: true }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenRepeat; objectName: "createHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true }
        Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "createSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Creating…") : qsTr("Create vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitCreate() }
            OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
        }
    }
    ColumnLayout {
        objectName: "welcomeJoin"
        anchors.centerIn: parent
        width: Math.min(420, parent.width)
        spacing: theme.spaceL
        visible: main.welcomeMode === "join"
        Label { text: qsTr("Join your vault from another device"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            text: qsTr("On your phone open Settings → Devices → Add device. On another computer open Devices → Add device. Copy the pairing link and paste it here.")
        }
        LabeledField { id: joinLink; objectName: "joinLink"; label: qsTr("Pairing link") }
        LabeledField { id: joinPassword; objectName: "joinPassword"; label: qsTr("Master password"); secret: true }
        LabeledField { id: joinName; objectName: "joinName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name") }
        Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "joinSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Joining…") : qsTr("Join the vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitJoin() }
            OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
        }
    }
}
