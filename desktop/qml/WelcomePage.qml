import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

Item {
    id: welcomeRoot
    required property var main
    property bool createHidden: false
    property string restorePath: ""

    function goto(mode) {
        clearPasswords()
        main.welcomeMode = mode
        main.wizardError = ""
    }
    function clearPasswords() {
        createPassword.text = ""
        createRepeat.text = ""
        createHiddenPassword.text = ""
        createHiddenRepeat.text = ""
        joinLink.text = ""
        joinPassword.text = ""
        joinName.text = ""
        restorePassword.text = ""
        restoreName.text = ""
        createHidden = false
        restorePath = ""
    }
    function localPath(url) {
        const text = String(url)
        return text.indexOf("file://") === 0 ? decodeURIComponent(text.substring(7)) : text
    }
    function fileName(path) {
        const parts = path.split("/")
        return parts[parts.length - 1]
    }
    function submitCreate() {
        if (!welcomeRoot.createReady) {
            return
        }
        main.api.initVault(createPassword.field.text, createRepeat.field.text, createName.field.text, main.welcomeImport, createHidden ? createHiddenPassword.field.text : "", createHidden ? createHiddenRepeat.field.text : "")
    }
    function submitJoin() {
        if (!welcomeRoot.joinReady) {
            return
        }
        main.api.joinVault(joinLink.field.text, joinPassword.field.text, joinName.field.text)
    }
    function submitRestore() {
        if (!welcomeRoot.restoreReady) {
            return
        }
        main.api.restoreBackup(restorePath, restorePassword.field.text, restoreName.field.text)
    }
    readonly property string createReason: createPassword.text.length === 0 ? qsTr("Type a master password to create the vault")
        : createRepeat.text.length === 0 ? qsTr("Type the master password again to confirm it")
        : createHidden && createHiddenPassword.text.length === 0 ? qsTr("Type a hidden password or turn the hidden space off")
        : createHidden && createHiddenRepeat.text.length === 0 ? qsTr("Type the hidden password again to confirm it")
        : ""
    readonly property bool createReady: !main.wizardBusy && createReason.length === 0 && createPassword.issue.length === 0 && createRepeat.issue.length === 0 && (!createHidden || (createHiddenPassword.issue.length === 0 && createHiddenRepeat.issue.length === 0))
    readonly property string joinReason: joinLink.text.length === 0 ? qsTr("Paste the pairing link from the other device")
        : joinPassword.text.length === 0 ? qsTr("Enter the master password to join the vault")
        : ""
    readonly property bool joinReady: !main.wizardBusy && joinReason.length === 0 && joinPassword.issue.length === 0
    readonly property string restoreReason: restorePath.length === 0 ? qsTr("Choose a Tessera backup file to restore")
        : restorePassword.text.length === 0 ? qsTr("Enter the password you set when the backup was made")
        : ""
    readonly property bool restoreReady: !main.wizardBusy && restoreReason.length === 0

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
        Item { Layout.preferredHeight: theme.spaceL }
        OverlayButton {
            objectName: "welcomeCreateButton"
            variant: "primary"
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 260
            Layout.preferredHeight: 36
            text: qsTr("Create a new vault")
            onClicked: { main.welcomeImport = false; welcomeRoot.goto("create") }
        }
        OverlayButton {
            objectName: "welcomeJoinButton"
            variant: "quiet"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("I already use Tessera on another device")
            onClicked: { main.welcomeImport = false; welcomeRoot.goto("join") }
        }
        OverlayButton {
            objectName: "welcomeRestoreButton"
            variant: "quiet"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Restore from a backup")
            onClicked: { main.welcomeImport = false; welcomeRoot.goto("restore") }
        }
        OverlayButton {
            objectName: "welcomeImportButton"
            variant: "quiet"
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Moving from another password manager?")
            onClicked: { main.welcomeImport = true; welcomeRoot.goto("create") }
        }
    }
    ColumnLayout {
        objectName: "welcomeCreate"
        anchors.centerIn: parent
        width: Math.min(420, parent.width)
        spacing: theme.spaceL
        visible: main.welcomeMode === "create"
        Label { text: qsTr("Create a new vault"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: main.welcomeImport ? qsTr("After creating the vault you choose what to import from your other password manager.") : qsTr("Choose a master password. It opens the vault on every device, and nobody can recover it if it is lost, so keep it somewhere safe")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        LabeledField { id: createPassword; objectName: "createPassword"; label: qsTr("Master password (at least 8 characters)"); secret: true; issue: text.length > 0 && text.length < 8 ? qsTr("The master password needs at least 8 characters") : ""; onAccepted: welcomeRoot.submitCreate() }
        LabeledField { id: createRepeat; objectName: "createRepeat"; label: qsTr("Repeat the password"); secret: true; issue: text.length > 0 && text !== createPassword.text ? qsTr("The passwords do not match") : ""; onAccepted: welcomeRoot.submitCreate() }
        LabeledField { id: createName; objectName: "createName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name"); onAccepted: welcomeRoot.submitCreate() }
        OverlayButton {
            objectName: "createHiddenToggle"
            variant: "quiet"
            flush: true
            Layout.alignment: Qt.AlignLeft
            text: qsTr("Add a hidden space (optional)")
            onClicked: {
                welcomeRoot.createHidden = !welcomeRoot.createHidden
                if (!welcomeRoot.createHidden) {
                    createHiddenPassword.text = ""
                    createHiddenRepeat.text = ""
                }
            }
        }
        Label { objectName: "createHiddenIntro"; visible: welcomeRoot.createHidden; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("A hidden space is a separate set of entries with its own password. You can make more than one. Nothing in the ordinary vault points to them."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenPassword; objectName: "createHiddenPassword"; label: qsTr("Hidden password (at least 8 characters)"); secret: true; issue: text.length > 0 && text.length < 8 ? qsTr("The hidden password needs at least 8 characters") : (text.length > 0 && text === createPassword.text ? qsTr("The hidden password must be different from the ordinary one") : ""); onAccepted: welcomeRoot.submitCreate() }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenRepeat; objectName: "createHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true; issue: text.length > 0 && text !== createHiddenPassword.text ? qsTr("The passwords do not match") : ""; onAccepted: welcomeRoot.submitCreate() }
        Label { objectName: "createError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "createSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Creating…") : qsTr("Create vault"); enabled: welcomeRoot.createReady; onClicked: welcomeRoot.submitCreate() }
            OverlayButton { variant: "quiet"; objectName: "createBack"; text: qsTr("Back"); enabled: !main.wizardBusy; onClicked: welcomeRoot.goto("choices") }
        }
        Label { objectName: "createHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.createReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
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
            text: qsTr("On the other device open Devices → Add a device and copy the pairing link here.")
        }
        LabeledField { id: joinLink; objectName: "joinLink"; label: qsTr("Pairing link"); onAccepted: welcomeRoot.submitJoin() }
        LabeledField { id: joinPassword; objectName: "joinPassword"; label: qsTr("Master password"); secret: true; issue: text.length > 0 && text.length < 8 ? qsTr("The master password needs at least 8 characters") : ""; onAccepted: welcomeRoot.submitJoin() }
        LabeledField { id: joinName; objectName: "joinName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name"); onAccepted: welcomeRoot.submitJoin() }
        Label { objectName: "joinError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "joinSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Joining…") : qsTr("Join the vault"); enabled: welcomeRoot.joinReady; onClicked: welcomeRoot.submitJoin() }
            OverlayButton { variant: "quiet"; objectName: "joinBack"; text: qsTr("Back"); enabled: !main.wizardBusy; onClicked: welcomeRoot.goto("choices") }
        }
        Label { objectName: "joinHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.joinReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    }
    ColumnLayout {
        objectName: "welcomeRestore"
        anchors.centerIn: parent
        width: Math.min(420, parent.width)
        spacing: theme.spaceL
        visible: main.welcomeMode === "restore"
        Label { text: qsTr("Restore from a backup"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            text: qsTr("Bring back a vault from a Tessera backup file. It starts here as a new vault, and you can add your other devices to it afterwards")
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            OverlayButton {
                objectName: "restoreChoose"
                iconName: "archive"
                text: welcomeRoot.restorePath.length > 0 ? qsTr("Choose another file") : qsTr("Choose the backup file")
                onClicked: restoreFileDialog.open()
            }
            Label {
                objectName: "restoreFileName"
                Layout.fillWidth: true
                visible: welcomeRoot.restorePath.length > 0
                text: welcomeRoot.fileName(welcomeRoot.restorePath)
                color: theme.windowText
                font.pixelSize: theme.fontBody
                elide: Text.ElideMiddle
            }
        }
        LabeledField { id: restorePassword; objectName: "restorePassword"; label: qsTr("Master password of the backup"); secret: true; onAccepted: welcomeRoot.submitRestore() }
        LabeledField { id: restoreName; objectName: "restoreName"; label: qsTr("Device name"); onAccepted: welcomeRoot.submitRestore() }
        Label { objectName: "restoreError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "restoreSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Restoring…") : qsTr("Restore the vault"); enabled: welcomeRoot.restoreReady; onClicked: welcomeRoot.submitRestore() }
            OverlayButton { variant: "quiet"; objectName: "restoreBack"; text: qsTr("Back"); enabled: !main.wizardBusy; onClicked: welcomeRoot.goto("choices") }
        }
        Label { objectName: "restoreHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.restoreReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
    }

    RowLayout {
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.rightMargin: theme.spaceXxl
        anchors.topMargin: theme.spaceXxl
        OverlayButton {
            id: welcomeLanguage
            objectName: "welcomeLanguage"
            variant: "quiet"
            compact: true
            iconName: "globe"
            text: main.currentLanguageLabel()
            hint: qsTr("Language")
            hintSuppressed: welcomeLanguageMenu.visible
            onClicked: welcomeLanguageMenu.popup(welcomeLanguage, welcomeLanguage.width - welcomeLanguageMenu.width, welcomeLanguage.height)
        }
    }

    TesseraMenu {
        id: welcomeLanguageMenu
        objectName: "welcomeLanguageMenu"
        Instantiator {
            model: main.languages
            delegate: TesseraMenuItem {
                required property var modelData
                objectName: "welcomeLanguage:" + modelData[0]
                text: modelData[1]
                checkable: true
                checked: (main.settings.language || "system") === modelData[0]
                onTriggered: { welcomeLanguageMenu.close(); main.api.setLanguage(modelData[0]) }
            }
            onObjectAdded: (index, object) => welcomeLanguageMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => welcomeLanguageMenu.removeItem(object)
        }
    }

    FileDialog {
        id: restoreFileDialog
        title: qsTr("Restore from a backup")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Tessera backup") + " (*.tessera)", qsTr("All files") + " (*)"]
        onAccepted: {
            welcomeRoot.restorePath = welcomeRoot.localPath(selectedFile)
            main.wizardError = ""
        }
    }
}
