import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

Item {
    id: welcomeRoot
    required property var main
    property bool createHidden: false
    property string restorePath: ""
    property string restoreError: ""

    function goto(mode) {
        main.welcomeMode = mode
        main.wizardError = ""
        restoreError = ""
        createHidden = false
    }
    function clearPasswords() {
        createPassword.text = ""
        createRepeat.text = ""
        createHiddenPassword.text = ""
        createHiddenRepeat.text = ""
        joinPassword.text = ""
        createHidden = false
        restorePath = ""
        restoreError = ""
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
    readonly property string createReason: createPassword.text.length === 0 ? qsTr("Enter a master password")
        : createPassword.text.length < 8 ? qsTr("The master password needs at least 8 characters")
        : createRepeat.text !== createPassword.text ? qsTr("The passwords do not match")
        : createHidden && createHiddenPassword.text.length === 0 ? qsTr("Enter a hidden password")
        : createHidden && createHiddenPassword.text.length < 8 ? qsTr("The hidden password needs at least 8 characters")
        : createHidden && createHiddenRepeat.text !== createHiddenPassword.text ? qsTr("The passwords do not match")
        : createHidden && createHiddenPassword.text === createPassword.text ? qsTr("The hidden password must be different from the ordinary one")
        : ""
    readonly property bool createReady: !main.wizardBusy && createReason.length === 0
    readonly property string joinReason: joinLink.text.length === 0 ? qsTr("Paste the pairing link from the other device")
        : joinPassword.text.length === 0 ? qsTr("Enter the master password")
        : joinPassword.text.length < 8 ? qsTr("The master password needs at least 8 characters")
        : ""
    readonly property bool joinReady: !main.wizardBusy && joinReason.length === 0
    readonly property string restoreReason: restorePath.length === 0 ? qsTr("Choose the backup file")
        : restorePassword.text.length === 0 ? qsTr("Enter the master password of the backup")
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
        LabeledField { id: createPassword; objectName: "createPassword"; label: qsTr("Master password (at least 8 characters)"); secret: true; onAccepted: welcomeRoot.submitCreate() }
        LabeledField { id: createRepeat; objectName: "createRepeat"; label: qsTr("Repeat the password"); secret: true; error: text.length > 0 && text !== createPassword.text ? qsTr("The passwords do not match") : ""; onAccepted: welcomeRoot.submitCreate() }
        LabeledField { id: createName; objectName: "createName"; label: qsTr("Device name"); onAccepted: welcomeRoot.submitCreate() }
        OverlayButton { objectName: "createHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Add a hidden space (optional)"); onClicked: welcomeRoot.createHidden = !welcomeRoot.createHidden }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenPassword; objectName: "createHiddenPassword"; label: qsTr("Hidden password (at least 8 characters)"); secret: true; onAccepted: welcomeRoot.submitCreate() }
        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenRepeat; objectName: "createHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true; error: text.length > 0 && text !== createHiddenPassword.text ? qsTr("The passwords do not match") : ""; onAccepted: welcomeRoot.submitCreate() }
        Label { objectName: "createError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        Label { objectName: "createHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.createReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "createSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Creating…") : qsTr("Create vault"); enabled: welcomeRoot.createReady; onClicked: welcomeRoot.submitCreate() }
            OverlayButton { variant: "quiet"; objectName: "createBack"; text: qsTr("Back"); onClicked: welcomeRoot.goto("choices") }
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
            text: qsTr("On the other device open Devices → Add a device and copy the pairing link here.")
        }
        LabeledField { id: joinLink; objectName: "joinLink"; label: qsTr("Pairing link"); onAccepted: welcomeRoot.submitJoin() }
        LabeledField { id: joinPassword; objectName: "joinPassword"; label: qsTr("Master password"); secret: true; onAccepted: welcomeRoot.submitJoin() }
        LabeledField { id: joinName; objectName: "joinName"; label: qsTr("Device name"); onAccepted: welcomeRoot.submitJoin() }
        Label { objectName: "joinError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
        Label { objectName: "joinHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.joinReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "joinSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Joining…") : qsTr("Join the vault"); enabled: welcomeRoot.joinReady; onClicked: welcomeRoot.submitJoin() }
            OverlayButton { variant: "quiet"; objectName: "joinBack"; text: qsTr("Back"); onClicked: welcomeRoot.goto("choices") }
        }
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
            text: qsTr("Bring back a vault from a backup file. It starts here as a new vault, and you can add your other devices to it afterwards")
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
        Label { objectName: "restoreError"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.wizardError.length > 0 ? main.wizardError : welcomeRoot.restoreError; color: theme.danger; font.pixelSize: theme.fontSmall }
        Label { objectName: "restoreHint"; Layout.fillWidth: true; wrapMode: Text.WordWrap; visible: text.length > 0 && !main.wizardBusy; text: welcomeRoot.restoreReason; color: theme.placeholderText; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            OverlayButton { objectName: "restoreSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Restoring…") : qsTr("Restore the vault"); enabled: welcomeRoot.restoreReady; onClicked: welcomeRoot.submitRestore() }
            OverlayButton { variant: "quiet"; objectName: "restoreBack"; text: qsTr("Back"); onClicked: welcomeRoot.goto("choices") }
        }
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
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Language")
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
