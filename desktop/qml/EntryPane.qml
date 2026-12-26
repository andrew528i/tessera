import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: pane
    required property var main
    readonly property var history: main.historyVersions && main.historyVersions.path === main.selectedPath ? main.historyVersions.versions : null
    readonly property var dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
    property bool slowDetails: false
    readonly property bool several: main.selectedPaths.length > 1
    property double editedClock: Date.now()
    function resetEditor() { editorForm.reset() }
    function setPassword(password) {
        if (editorForm.visible) {
            editorForm.setPassword(password)
        }
    }
    property var afterDiscard: () => {}
    function leaveEditor(then) {
        if (editorForm.changed()) {
            afterDiscard = then
            discardDialog.open()
        } else {
            main.cancelEditor()
            then()
        }
    }
    function requestCloseEditor() { leaveEditor(() => {}) }
    function trashEditedEntry() {
        const path = editorForm.originalPath
        if (path.length === 0) {
            return
        }
        if (editorForm.changed()) {
            trashDraftDialog.open()
            return
        }
        main.cancelEditor()
        main.applyDelete([path])
    }
    function confirmTrashEditedEntry() {
        const path = editorForm.originalPath
        main.cancelEditor()
        if (path.length > 0) {
            main.applyDelete([path])
        }
    }
    clip: true
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: theme.mid

    TesseraPalette { id: theme }

    Connections {
        target: pane.main
        function onSelectedPathChanged() {
            historyView.openVersion = ""
            pane.slowDetails = false
            pane.editedClock = Date.now()
            slowTimer.restart()
        }
        function onCardPageRequested(index) {
            if (detailsPanel.isCard) {
                detailsPanel.showCardPage(index)
            }
        }
        function onDetailsTabChanged() {
            historyView.openVersion = ""
        }
        function onHistoryReloaded() {
            historyView.reloaded()
        }
        function onEditorResetRequested() { editorForm.reset() }
        function onUnlockedNow() {
            if (editorForm.originalPath.length > 0 && !editorForm.creating && main.status.unlocked) {
                main.pendingEditorReload = true
                main.api.editEntry(editorForm.originalPath)
            }
        }
        function onEditorValuesRequested() {
            const path = main.pendingEditorPath
            const entry = path && path.length > 0 ? main.itemById(path) : {}
            if (main.pendingEditorReload) {
                main.pendingEditorReload = false
                editorForm.reloadValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected, main.pendingEditorOptions)
                main.reportEditorState()
                return
            }
            editorForm.start(entry && entry.path ? entry : {}, !(path && path.length > 0))
            editorForm.setValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected, main.pendingEditorOptions)
            if (path && path.length > 0) {
                editorForm.originalPath = path
                editorForm.creating = false
            }
        }
        function onEditorTotpRequested() {
            editorForm.setTotp(main.pendingEditorTotp, main.pendingEditorTotpReplace, main.pendingEditorTotpOld, main.pendingEditorTotpNew, main.pendingEditorTotpSite)
        }
    }

    Timer {
        id: slowTimer
        interval: 300
        onTriggered: pane.slowDetails = true
    }

    EmptyState {
        objectName: "detailsEmpty"
        visible: !main.editing && !main.creatingEntry && (pane.several || main.selectedPath.length === 0)
        anchors.fill: parent
        text: pane.several ? qsTr("%1 selected").arg(main.selectedPaths.length) : qsTr("Select an entry to see its details")
    }

    ColumnLayout {
        id: detailsColumn
        objectName: "detailsColumn"
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceXl : theme.spaceXxl
        spacing: theme.spaceM
        visible: !main.editing && !main.creatingEntry && !pane.several && main.selectedPath.length > 0 && main.detailsTab === "details"

        EntryDetails {
            id: detailsPanel
            objectName: "mainDetails"
            shortcuts: ({ "edit": main.shortcuts.edit })
            clipboardSeconds: main.settings.clipboardSeconds || 15
            visible: main.detailsLoaded
            Layout.fillWidth: true
            Layout.fillHeight: true
            embedded: true
            entry: main.detailsEntry
            icon: main.detailsEntry.icon || ""
            fields: main.detailsFields
            attachments: main.detailsAttachments
            totpCode: main.detailsTotp
            expiresAt: main.detailsExpires
            ready: main.detailsLoaded
            fieldsLoaded: main.detailsLoaded
            throttleSeconds: main.throttleSeconds
            throttleMessage: main.throttleMessage
            loading: main.detailsLoading
            loadError: main.detailsError
            pageActive: main.section === "passwords" && main.visible
            totpPeriod: main.detailsEntry.totpPeriod || 30
            editedText: main.detailsEntry.modified ? qsTr("Edited %1").arg(main.timeAgo(main.detailsEntry.modified, pane.editedClock)) : ""
            cardFace: (number, url, tile) => JSON.parse(main.api.cardFace(number, url, tile))
            wifiNetwork: (title, username) => main.api.wifiNetwork(title, username)
            wifiCode: (network, password) => main.api.wifiCode(network, password)
            renderMarkdown: (text, link, code) => JSON.parse(main.api.markdown(text, link, code))
            onCopyRequested: function(value, message, validUntil, sensitive) { main.api.copyValue(value, message, validUntil, sensitive) }
            onWebsiteOpenRequested: url => main.api.openUrl(url)
            onOpenRequested: main.api.openUrl(main.detailsEntry.url || "")
            onEditRequested: main.startEdit()
            onDeleteRequested: function(path) { main.deleteSelected() }
            onRefreshRequested: main.api.loadDetails(main.selectedPath, !!main.detailsEntry.hasTotp, true, main.detailsEntry.totpPeriod || 30)
            onRetryRequested: main.retryDetails()
            onHistoryRequested: main.openHistory()
            onPasskeyExportRequested: (path, credential, password, file) => main.api.exportPasskey(path, credential, password, file)
            onPasskeyNameRequested: (path, credential, label) => main.api.namePasskey(path, credential, label)
            onPasskeyRemoveRequested: (path, credential, site) => main.api.removePasskey(path, credential, site)
            onTaskMarkRequested: (path, revision, line, done, label) => main.markTask(path, revision, line, done, label)
            onCloseRequested: main.selectedPath = ""
        }

        Item {
            visible: !main.detailsLoaded
            Layout.fillWidth: true
            Layout.fillHeight: true

            Label {
                objectName: "detailsLoading"
                visible: pane.slowDetails && main.detailsError.length === 0
                anchors.centerIn: parent
                text: qsTr("Loading…")
                color: theme.placeholderText
                font.pixelSize: theme.fontBody
            }
            EmptyState {
                objectName: "detailsErrorState"
                visible: main.detailsError.length > 0
                anchors.fill: parent
                title: qsTr("Could not load")
                text: main.detailsError
                actionText: qsTr("Try again")
                actionObjectName: "detailsRetryButton"
                onActionTriggered: main.retryDetails()
            }
        }
    }

    HistoryView {
        id: historyView
        objectName: "historyView"
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceXl : theme.spaceXxl
        visible: !main.editing && !main.creatingEntry && !pane.several && main.selectedPath.length > 0 && main.detailsTab === "history"
        versions: pane.history
        nowChanges: main.historyVersions && main.historyVersions.path === main.selectedPath ? main.historyVersions.now : null
        markdownNotes: main.detailsFields.some(field => field.name === "notes" && !!field.markdown)
        renderMarkdown: (text, link, code) => JSON.parse(main.api.markdown(text, link, code))
        onLinkOpenRequested: url => main.api.openUrl(url)
        error: main.historyError
        entryTitle: main.detailsEntry.title || ""
        dateLocale: pane.dateLocale
        onBackRequested: main.detailsTab = "details"
        onVersionRequested: version => main.loadHistoryVersion(version)
        onCopyRequested: (value, message, sensitive) => main.api.copyValue(value, message, 0, sensitive)
        onRetryRequested: main.openHistory()
        onRestoreRequested: (version, title, when) => {
            restoreVersionConfirm.version = version
            restoreVersionConfirm.entryTitle = title
            restoreVersionConfirm.when = when
            restoreVersionConfirm.open()
        }
    }

    EntryForm {
        id: editorForm
        objectName: "mainEditor"
        visible: main.editing || main.creatingEntry
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.topMargin: theme.spaceXl
        anchors.bottomMargin: theme.spaceXl
        width: Math.min(parent.width - 2 * theme.spaceXl, 560)
        iconSource: main.creatingEntry ? "" : main.detailsEntry.icon || ""
        typedValue: (name, text) => main.api.typedValue(name, text)
        typedShown: (name, value) => main.api.typedShown(name, value)
        renderMarkdown: (text, link, code) => JSON.parse(main.api.markdown(text, link, code))
        looksMarkdown: text => main.api.looksMarkdown(text)
        listEdit: (text, cursor) => JSON.parse(main.api.continueList(text, cursor))
        highlightMarkdown: (document, colors) => main.api.highlightMarkdown(document, colors)
        onLinkOpenRequested: url => main.api.openUrl(url)
        onCopyValueRequested: (value, message, sensitive) => main.api.copyValue(value, message, 0, sensitive)
        totpReplacement: (oldValue, newValue, site) => main.api ? main.api.totpReplacement(oldValue, newValue, site) : ""
        fieldProblem: (name, value) => main.api ? main.api.fieldProblem(name, value) : ""
        canTrash: true
        sshKeys: main.api.sshKeys
        groups: main.groupPaths.map(path => path.split("/").join(" / "))
        maxCardsHeight: height
        onEdited: {}
        onSaveRequested: function(request) { main.api.saveEntryFrom("main", JSON.stringify(request)) }
        onGenerateRequested: main.requestPassword()
        onTotpCaptureRequested: main.api.captureEditorTotp("main", editorForm.originalPath, editorForm.title.trim(), editorForm.totpUri)
        cameraPresent: main.camera.present === true
        onVisibleChanged: if (visible && main.api) main.api.lookForCamera()
        onTotpScanRequested: scanCodeDialog.open()
        onTotpWaiting: message => main.showMessage(message, false)
        onTotpDiscarded: {
            main.api.discardEditorTotp("main", editorForm.originalPath)
            main.showMessage(qsTr("The scanned code was not saved."), false)
        }
        onCancelRequested: pane.requestCloseEditor()
        onCloseRequested: pane.requestCloseEditor()
        onTrashRequested: pane.trashEditedEntry()
    }

    ScanCodeDialog {
        id: scanCodeDialog
        main: pane.main
        onScanned: text => main.api.scannedEditorTotp("main", editorForm.originalPath, editorForm.title.trim(), editorForm.totpUri, text)
    }

    AppDialog {
        id: discardDialog
        objectName: "discardDialog"
        title: qsTr("Discard changes?")
        message: editorForm.creating ? qsTr("This entry has not been saved yet.") : qsTr("Your edits to this entry have not been saved.")
        acceptText: qsTr("Discard")
        acceptVariant: "danger"
        rejectText: qsTr("Keep editing")
        acceptObjectName: "discardAccept"
        rejectObjectName: "discardKeepEditing"
        onAccepted: {
            main.cancelEditor()
            pane.afterDiscard()
        }
        onRejected: Qt.callLater(editorForm.focusTitle)
    }

    AppDialog {
        id: trashDraftDialog
        objectName: "trashDraftDialog"
        title: qsTr("Move to trash?")
        message: qsTr("Your edits to this entry have not been saved.")
        acceptText: qsTr("Move to trash")
        acceptVariant: "danger"
        rejectText: qsTr("Keep editing")
        acceptObjectName: "trashDraftAccept"
        rejectObjectName: "trashDraftKeepEditing"
        onAccepted: pane.confirmTrashEditedEntry()
        onRejected: Qt.callLater(editorForm.focusTitle)
    }

    Timer {
        interval: 30000
        repeat: true
        running: pane.visible && !!main.detailsEntry.modified
        onTriggered: pane.editedClock = Date.now()
    }

    RestoreVersionDialog {
        id: restoreVersionConfirm
        main: pane.main
    }
}
