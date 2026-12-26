import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQuick.Window
import "Files.js" as Files

Item {
    id: welcomeRoot
    required property var main
    property bool createHidden: false
    property string restorePath: ""
    readonly property int fileRequest: -1
    readonly property string fileIssue: main.wizardField === "file" ? main.wizardError : tried && restorePath.length === 0 ? qsTr("Choose the Tessera backup file first") : ""
    property bool repeatLeft: false
    property bool hiddenRepeatLeft: false
    property bool tried: false
    property bool hiddenTried: false
    readonly property bool split: width >= 832
    readonly property int sideWidth: split ? Math.min(420, Math.round(width * 0.36)) : 0
    readonly property int columnWidth: Math.min(width >= 1200 && height >= 800 ? 440 : 400, width - sideWidth - 2 * theme.spaceXxl)
    readonly property int framePadding: 32
    readonly property bool onlyButtons: main.welcomeMode === "choices" && !split && main.roomHeight < 520
    readonly property bool framed: !split && !onlyButtons && width >= columnWidth + 2 * framePadding + 2 * theme.spaceHuge
    readonly property int barHeight: welcomeLanguage.y + welcomeLanguage.height
    readonly property int stepMargin: split ? 2 * theme.spaceHuge : theme.spaceS
    readonly property int stepTop: height <= wantedHeight ? barHeight + stepMargin : Math.max(barHeight + stepMargin, Math.min(Math.round((height - (split ? 520 : 600)) / 2), Math.round(height * 0.22)))
    readonly property int topOffset: Math.max(barHeight + theme.spaceS, Math.min(stepTop, height - card.height - theme.spaceHuge))
    readonly property int stepHeight: barHeight + stepMargin + card.height + stepMargin + (split ? 0 : barHeight)
    readonly property int sideHeight: sideColumn.implicitHeight + 2 * (theme.spaceHuge + theme.spaceXxl)
    readonly property int wantedHeight: Math.max(main.welcomeMode === "choices" ? 452 : sideHeight, stepHeight)
    readonly property bool centred: split && (main.welcomeMode === "choices" || stepHeight < sideHeight)
    readonly property string step: main.welcomeMode === "join" ? "join " + joinPage.shownMode + " " + joinPage.stage : main.welcomeMode + " " + createHidden
    readonly property bool fits: barHeight + stepMargin + card.height + theme.spaceHuge <= height
    readonly property int strength: createPassword.text.length > 0 && main.api && main.api.passwordStrength ? main.api.passwordStrength(createPassword.text) : 0

    function goto(mode) {
        clearPasswords()
        main.welcomeMode = mode
        main.wizardError = ""
        scroller.contentY = 0
        Qt.callLater(focusStep)
    }
    function reveal(item) {
        if (!item || !scroller.interactive) {
            return
        }
        let parentItem = item
        while (parentItem && parentItem !== scroller.contentItem) {
            parentItem = parentItem.parent
        }
        if (!parentItem) {
            return
        }
        const top = item.mapToItem(scroller.contentItem, 0, 0).y
        const bottom = top + item.height + theme.spaceL
        if (bottom > scroller.contentY + scroller.height) {
            scroller.contentY = Math.max(0, Math.min(bottom, scroller.contentHeight) - scroller.height)
        } else if (top - theme.spaceL < scroller.contentY) {
            scroller.contentY = Math.max(0, top - theme.spaceL)
        }
    }
    function focusStep() {
        if (main.welcomeMode === "create") {
            createPassword.field.forceActiveFocus()
        } else if (main.welcomeMode === "restore") {
            restoreChoose.forceActiveFocus()
        } else {
            createButton.forceActiveFocus()
        }
    }
    function clearPasswords() {
        createPassword.text = ""
        createRepeat.text = ""
        createHiddenPassword.text = ""
        createHiddenRepeat.text = ""
        restorePassword.text = ""
        createHidden = false
        restorePath = ""
        repeatLeft = false
        hiddenRepeatLeft = false
        tried = false
        hiddenTried = false
    }
    function firstMissing(fields) {
        for (const field of fields) {
            if (field.visible && (field.text.length === 0 || field.issue.length > 0)) {
                return field
            }
        }
        return null
    }
    function submitCreate() {
        if (main.wizardBusy) {
            return
        }
        tried = true
        hiddenTried = true
        repeatLeft = true
        hiddenRepeatLeft = true
        const missing = firstMissing([createPassword, createRepeat, createHiddenPassword, createHiddenRepeat])
        if (missing) {
            missing.field.forceActiveFocus()
            return
        }
        main.api.initVault(createPassword.field.text, createRepeat.field.text, "", main.welcomeImport, createHidden ? createHiddenPassword.field.text : "", createHidden ? createHiddenRepeat.field.text : "")
    }
    function submitRestore() {
        if (main.wizardBusy) {
            return
        }
        tried = true
        if (restorePath.length === 0) {
            restoreChoose.forceActiveFocus()
            return
        }
        if (restorePassword.text.length === 0) {
            restorePassword.field.forceActiveFocus()
            return
        }
        main.api.restoreBackup(restorePath, restorePassword.field.text, "")
    }
    function chooseBackup() {
        main.api.chooseFile("backup", qsTr("Restore from a backup"), "", fileRequest)
    }
    function setFileChosen(path, error) {
        if (path.length > 0) {
            restorePath = path
            main.wizardError = ""
            Qt.callLater(function() { restorePassword.field.forceActiveFocus() })
        } else if (error.length > 0) {
            restoreFileDialog.open()
        }
    }
    function startFolder() {
        const downloads = StandardPaths.locate(StandardPaths.DownloadLocation, "", StandardPaths.LocateDirectory)
        return String(downloads).length > 0 ? downloads : StandardPaths.writableLocation(StandardPaths.HomeLocation)
    }
    function strengthText(score) {
        return score >= 4 ? qsTr("Strong password") : score === 3 ? qsTr("Good password") : score === 2 ? qsTr("Fair password: a few more words make it much stronger") : qsTr("Weak password: a short sentence of unusual words is easier to remember and much stronger")
    }
    readonly property string passwordIssue: createPassword.text.length === 0 ? (tried ? qsTr("Type a master password") : "")
        : createPassword.text.length < 8 && (tried || !createPassword.field.activeFocus) ? qsTr("The master password needs at least 8 characters") : ""
    readonly property string repeatIssue: createRepeat.text.length === 0 ? (tried ? qsTr("Type the master password again") : "")
        : repeatLeft && createRepeat.text !== createPassword.text ? qsTr("The passwords do not match") : ""
    readonly property string hiddenIssue: !createHidden ? "" : createHiddenPassword.text.length === 0 ? (hiddenTried ? qsTr("Type a password for the hidden space, or close it") : "")
        : createHiddenPassword.text.length < 8 && (hiddenTried || !createHiddenPassword.field.activeFocus) ? qsTr("The hidden password needs at least 8 characters")
        : createHiddenPassword.text === createPassword.text ? qsTr("The hidden password must be different from the master password") : ""
    readonly property string hiddenRepeatIssue: !createHidden ? "" : createHiddenRepeat.text.length === 0 ? (hiddenTried ? qsTr("Type the hidden password again") : "")
        : hiddenRepeatLeft && createHiddenRepeat.text !== createHiddenPassword.text ? qsTr("The passwords do not match") : ""

    TesseraPalette { id: theme }

    Rectangle {
        objectName: "welcomeSide"
        visible: welcomeRoot.split
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: welcomeRoot.sideWidth
        color: theme.base

        ColumnLayout {
            id: sideColumn
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: theme.spaceHuge + theme.spaceXxl
            anchors.rightMargin: theme.spaceHuge + theme.spaceXxl
            spacing: theme.spaceL
            Mark { size: 64 }
            Label { Layout.topMargin: theme.spaceM; text: qsTr("Tessera"); color: theme.windowText; font.pixelSize: theme.fontDisplay; font.weight: Font.DemiBold }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Your passwords, encrypted on your own devices and synced between them directly.")
                color: theme.placeholderText
                font.pixelSize: theme.fontBody
                lineHeight: 1.25
            }
        }
    }

    Flickable {
        id: scroller
        objectName: "welcomeScroller"
        anchors.fill: parent
        anchors.leftMargin: welcomeRoot.sideWidth
        contentWidth: width
        contentHeight: card.y + card.height + theme.spaceHuge
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        ScrollBar.vertical: TesseraScrollBar { }

        Rectangle {
            id: card
            objectName: "welcomeCard"
            x: Math.round((scroller.width - width) / 2)
            y: welcomeRoot.centred ? Math.max(welcomeRoot.topOffset, Math.round((scroller.height - height + (main.welcomeMode === "choices" ? 0 : welcomeRoot.barHeight)) / 2)) : welcomeRoot.topOffset
            width: welcomeRoot.columnWidth + (welcomeRoot.framed ? 2 * welcomeRoot.framePadding : 0)
            height: steps.y + steps.implicitHeight + (welcomeRoot.framed ? welcomeRoot.framePadding : 0)
            radius: theme.radiusL
            color: welcomeRoot.framed ? theme.base : "transparent"
            border.width: welcomeRoot.framed ? 1 : 0
            border.color: theme.mid

            Item {
                id: steps
                x: welcomeRoot.framed ? welcomeRoot.framePadding : 0
                y: welcomeRoot.framed ? welcomeRoot.framePadding - (main.welcomeMode === "choices" || joinPage.visible && joinPage.arriving ? 0 : theme.spaceL) : 0
                width: welcomeRoot.columnWidth
                implicitHeight: main.welcomeMode === "create" ? createColumn.implicitHeight
                    : main.welcomeMode === "join" ? joinPage.contentHeight
                    : main.welcomeMode === "restore" ? restoreColumn.implicitHeight
                    : choicesColumn.implicitHeight

                ColumnLayout {
                    id: choicesColumn
                    objectName: "welcomeChoices"
                    width: parent.width
                    spacing: theme.spaceL
                    visible: main.welcomeMode === "choices"
                    Mark {
                        objectName: "welcomeMark"
                        visible: !welcomeRoot.split && !welcomeRoot.onlyButtons
                        Layout.alignment: Qt.AlignHCenter
                        size: 56
                    }
                    Label {
                        objectName: "welcomeTitle"
                        visible: !welcomeRoot.split && !welcomeRoot.onlyButtons
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("Tessera")
                        color: theme.windowText
                        font.pixelSize: theme.fontDisplay
                        font.weight: Font.DemiBold
                    }
                    Label {
                        objectName: "welcomeSubtitle"
                        visible: !welcomeRoot.split && !welcomeRoot.onlyButtons
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: qsTr("Your passwords, encrypted on your own devices and synced between them directly.")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontBody
                    }
                    Item { visible: !welcomeRoot.split && !welcomeRoot.onlyButtons; Layout.preferredHeight: theme.spaceS }
                    OverlayButton {
                        id: createButton
                        objectName: "welcomeCreateButton"
                        variant: "primary"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 38
                        text: qsTr("Create a new vault")
                        onClicked: { main.welcomeImport = false; welcomeRoot.goto("create") }
                    }
                    OverlayButton {
                        objectName: "welcomeJoinButton"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 38
                        text: qsTr("I already use Tessera on another device")
                        onClicked: { main.welcomeImport = false; welcomeRoot.goto("join") }
                    }
                    OverlayButton {
                        objectName: "welcomeRestoreButton"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 38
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
                    id: createColumn
                    objectName: "welcomeCreate"
                    width: parent.width
                    spacing: theme.spaceL
                    visible: main.welcomeMode === "create"
                    enabled: !main.wizardBusy
                    OverlayButton { objectName: "createBack"; visible: !welcomeRoot.split; variant: "quiet"; flush: true; iconName: "back"; text: qsTr("Back"); Layout.alignment: Qt.AlignLeft; onClicked: welcomeRoot.goto("choices") }
                    Label { objectName: "createTitle"; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.welcomeImport ? qsTr("First a master password, then the import") : qsTr("Choose a master password"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
                    Label {
                        objectName: "createIntro"
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("It opens Tessera on all your devices. Nobody can reset it, not even us, so keep it somewhere safe.")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }
                    LabeledField {
                        id: createPassword
                        objectName: "createPassword"
                        readonly property bool rated: text.length >= 8 && issue.length === 0
                        label: qsTr("Master password")
                        secret: true
                        reservedLines: 2
                        longestNote: [0, 2, 3, 4].map(score => welcomeRoot.strengthText(score)).reduce((longest, text) => text.length > longest.length ? text : longest)
                        issue: welcomeRoot.passwordIssue
                        note: rated ? welcomeRoot.strengthText(welcomeRoot.strength) : issue.length > 0 ? "" : qsTr("The master password needs at least 8 characters")
                        noteColor: !rated ? theme.placeholderText : welcomeRoot.strength >= 3 ? theme.synced : welcomeRoot.strength === 2 ? theme.warningText : theme.danger
                        onAccepted: createRepeat.field.forceActiveFocus()
                    }
                    LabeledField {
                        id: createRepeat
                        objectName: "createRepeat"
                        label: qsTr("Repeat the master password")
                        secret: true
                        reservedLines: 1
                        issue: welcomeRoot.repeatIssue
                        onAccepted: welcomeRoot.createHidden ? createHiddenPassword.field.forceActiveFocus() : welcomeRoot.submitCreate()
                        Connections { target: createRepeat.field; function onActiveFocusChanged() { if (!createRepeat.field.activeFocus && createRepeat.text.length > 0) welcomeRoot.repeatLeft = true } }
                    }
                    ColumnLayout {
                        objectName: "createHiddenSection"
                        Layout.fillWidth: true
                        spacing: theme.spaceS
                        OverlayButton {
                            objectName: "createHiddenToggle"
                            variant: "quiet"
                            flush: true
                            iconName: welcomeRoot.createHidden ? "minus" : "plus"
                            Layout.alignment: Qt.AlignLeft
                            text: welcomeRoot.createHidden ? qsTr("No hidden space") : qsTr("Also add a hidden space")
                            onClicked: {
                                welcomeRoot.createHidden = !welcomeRoot.createHidden
                                createHiddenPassword.text = ""
                                createHiddenRepeat.text = ""
                                welcomeRoot.hiddenRepeatLeft = false
                                welcomeRoot.hiddenTried = false
                                if (welcomeRoot.createHidden) {
                                    Qt.callLater(function() {
                                        createHiddenPassword.field.forceActiveFocus()
                                        welcomeRoot.reveal(createSubmitButton)
                                    })
                                }
                            }
                        }
                        Label { objectName: "createHiddenIntro"; visible: welcomeRoot.createHidden; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("A hidden space is a second set of entries behind its own password. Unlocking with it shows only those entries, and nothing in the ordinary vault points to it. You can add more hidden spaces later."); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
                        LabeledField { visible: welcomeRoot.createHidden; id: createHiddenPassword; reservedLines: 1; objectName: "createHiddenPassword"; label: qsTr("Hidden space password"); secret: true; issue: welcomeRoot.hiddenIssue; onAccepted: createHiddenRepeat.field.forceActiveFocus() }
                        LabeledField {
                            visible: welcomeRoot.createHidden
                            id: createHiddenRepeat
                            reservedLines: 1
                            objectName: "createHiddenRepeat"
                            label: qsTr("Repeat the hidden space password")
                            secret: true
                            issue: welcomeRoot.hiddenRepeatIssue
                            onAccepted: welcomeRoot.submitCreate()
                            Connections { target: createHiddenRepeat.field; function onActiveFocusChanged() { if (!createHiddenRepeat.field.activeFocus && createHiddenRepeat.text.length > 0) welcomeRoot.hiddenRepeatLeft = true } }
                        }
                    }
                    SteadyLabel { objectName: "createError"; live: parent.visible; wanted: main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
                    OverlayButton { id: createSubmitButton; objectName: "createSubmit"; variant: "primary"; Layout.fillWidth: true; Layout.preferredHeight: 38; text: main.wizardBusy ? qsTr("Creating…") : main.welcomeImport ? qsTr("Create the vault and import") : qsTr("Create the vault"); onClicked: welcomeRoot.submitCreate() }
                }

                JoinPage {
                    id: joinPage
                    objectName: "welcomeJoin"
                    main: welcomeRoot.main
                    embedded: true
                    ownBack: !welcomeRoot.split
                    width: parent.width
                    height: contentHeight
                    visible: main.welcomeMode === "join"
                    active: visible && welcomeRoot.visible
                    onBackRequested: welcomeRoot.goto("choices")
                }

                ColumnLayout {
                    id: restoreColumn
                    objectName: "welcomeRestore"
                    width: parent.width
                    spacing: theme.spaceL
                    visible: main.welcomeMode === "restore"
                    enabled: !main.wizardBusy
                    OverlayButton { objectName: "restoreBack"; visible: !welcomeRoot.split; variant: "quiet"; flush: true; iconName: "back"; text: qsTr("Back"); Layout.alignment: Qt.AlignLeft; onClicked: welcomeRoot.goto("choices") }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Restore from a backup"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                        text: qsTr("Bring back your vault from a Tessera backup file. Afterwards you can add your other devices to it.")
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: theme.spaceXs
                        OverlayButton {
                            id: restoreChoose
                            objectName: "restoreChoose"
                            Layout.fillWidth: true
                            Layout.preferredHeight: 38
                            iconName: "archive"
                            elide: Text.ElideMiddle
                            text: welcomeRoot.restorePath.length > 0 ? Files.name(welcomeRoot.restorePath) : qsTr("Choose the backup file")
                            hint: welcomeRoot.restorePath.length > 0 ? qsTr("Choose another file") : ""
                            invalid: welcomeRoot.fileIssue.length > 0
                            onClicked: welcomeRoot.chooseBackup()
                        }
                        Label { objectName: "restoreFileIssue"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: welcomeRoot.fileIssue; color: theme.danger; font.pixelSize: theme.fontSmall }
                    }
                    LabeledField { id: restorePassword; objectName: "restorePassword"; label: qsTr("Master password of the backup"); secret: true; issue: restorePassword.text.length === 0 && welcomeRoot.tried && welcomeRoot.restorePath.length > 0 ? qsTr("Type the password you used when the backup was made") : main.wizardField === "password" ? main.wizardError : ""; onEdited: main.wizardError = ""; onAccepted: welcomeRoot.submitRestore() }
                    SteadyLabel { objectName: "restoreError"; live: parent.visible; wanted: main.wizardField.length > 0 ? "" : main.wizardError; color: theme.danger; font.pixelSize: theme.fontSmall }
                    OverlayButton { objectName: "restoreSubmit"; variant: "primary"; Layout.fillWidth: true; Layout.preferredHeight: 38; text: main.wizardBusy ? qsTr("Restoring…") : qsTr("Restore the vault"); onClicked: welcomeRoot.submitRestore() }
                }
            }
        }
    }

    OverlayButton {
        objectName: "welcomeBack"
        parent: scroller.contentItem
        anchors.left: parent.left
        anchors.top: welcomeLanguage.top
        anchors.leftMargin: theme.spaceXxl
        visible: welcomeRoot.split && main.welcomeMode !== "choices" && !(main.welcomeMode === "join" && joinPage.arriving)
        enabled: !main.wizardBusy
        variant: "quiet"
        compact: true
        iconName: "back"
        text: qsTr("Back")
        onClicked: main.welcomeMode === "join" ? joinPage.goBack() : welcomeRoot.goto("choices")
    }

    OverlayButton {
        id: welcomeLanguage
        objectName: "welcomeLanguage"
        parent: scroller.contentItem
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.rightMargin: theme.spaceXxl
        anchors.topMargin: theme.spaceXxl
        variant: "quiet"
        compact: true
        iconName: "globe"
        text: main.currentLanguageName()
        hint: qsTr("Language")
        hintSuppressed: welcomeLanguageMenu.visible
        onClicked: welcomeLanguageMenu.popup(welcomeLanguage, welcomeLanguage.width - welcomeLanguageMenu.width, welcomeLanguage.height)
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
        currentFolder: welcomeRoot.startFolder()
        nameFilters: [qsTr("Tessera backup") + " (*.tessera)", qsTr("All files") + " (*)"]
        onAccepted: welcomeRoot.setFileChosen(Files.localPath(selectedFile), "")
    }

    Connections {
        target: welcomeRoot.Window.window
        function onActiveFocusItemChanged() {
            if (welcomeRoot.visible && welcomeRoot.Window.window) {
                Qt.callLater(welcomeRoot.reveal, welcomeRoot.Window.window.activeFocusItem)
            }
        }
    }

    Keys.onEscapePressed: if (main.welcomeMode !== "choices" && !main.wizardBusy) welcomeRoot.goto("choices")
    onVisibleChanged: if (visible) Qt.callLater(focusStep)
}
