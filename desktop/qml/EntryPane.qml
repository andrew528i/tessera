import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: pane
    required property var main
    readonly property var history: main.historyVersions && main.historyVersions.path === main.selectedPath ? main.historyVersions.versions : null
    readonly property var dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
    property string openVersion: ""
    property bool slowDetails: false
    property double editedClock: Date.now()
    function resetEditor() { editorForm.reset() }
    function versionKey(version) { return main.versionKey(version) }
    function versionDate(at) { return new Date(at).toLocaleString(dateLocale, "d MMM yyyy, HH:mm:ss") }
    function requestCloseEditor() {
        if (editorForm.changed()) {
            discardDialog.open()
        } else {
            main.cancelEditor()
        }
    }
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
            pane.openVersion = ""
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
            pane.openVersion = ""
        }
        function onHistoryReloaded() {
            const open = main.historyVersions.versions.find(version => pane.versionKey(version.version) === pane.openVersion)
            if (!open) {
                pane.openVersion = ""
            } else if (open.loaded === false) {
                main.loadHistoryVersion(open.version)
            }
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
        visible: !main.editing && !main.creatingEntry && main.selectedPath.length === 0
        anchors.fill: parent
        text: qsTr("Select an entry to see its details")
    }

    ColumnLayout {
        id: detailsColumn
        objectName: "detailsColumn"
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceS : theme.spaceXxl
        spacing: theme.spaceM
        visible: !main.editing && !main.creatingEntry && main.selectedPath.length > 0 && main.detailsTab === "details"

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
            onPasskeyExportRequested: (path, password, file) => main.api.exportPasskey(path, password, file)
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

    ColumnLayout {
        id: historyColumn
        objectName: "historyView"
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceS : theme.spaceXxl
        spacing: theme.spaceM
        visible: !main.editing && !main.creatingEntry && main.selectedPath.length > 0 && main.detailsTab === "history"

        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceS

            OverlayButton {
                objectName: "detailsTab"
                variant: "quiet"
                iconName: "back"
                Layout.preferredWidth: theme.controlHeight
                onClicked: main.detailsTab = "details"
                hint: qsTr("Back")
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Label {
                    Layout.fillWidth: true
                    text: qsTr("Earlier versions")
                    elide: Text.ElideRight
                    color: theme.windowText
                    font.pixelSize: theme.fontTitle
                    font.weight: Font.DemiBold
                }
                Label {
                    objectName: "historyEntryTitle"
                    Layout.fillWidth: true
                    text: main.detailsEntry.title || ""
                    elide: Text.ElideRight
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
            }
        }

        Label {
            visible: (pane.history === null && main.historyError.length === 0) || (pane.history !== null && pane.history.length > 0)
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXs
            text: pane.history === null ? qsTr("Loading history…") : qsTr("Click a version to see what it held.")
            wrapMode: Text.WordWrap
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }

        ListView {
            id: historyList
            objectName: "historyList"
            visible: pane.history !== null && pane.history.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: theme.spaceM
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: TesseraScrollBar {}
            model: pane.history || []
            delegate: Rectangle {
                id: versionCard
                required property var modelData
                required property int index
                readonly property string key: pane.versionKey(modelData.version)
                readonly property bool open: pane.openVersion === key
                readonly property bool pending: modelData.loaded === false
                readonly property string loadError: modelData.loadError || ""
                readonly property bool changed: modelData.differs.length > 0
                width: historyList.width - theme.spaceXl
                height: versionColumn.implicitHeight
                radius: theme.radiusL
                color: theme.base
                border.width: 1
                border.color: theme.mid

                ColumnLayout {
                    id: versionColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    spacing: 0

                    AbstractButton {
                        id: versionHeader
                        objectName: "version:" + versionCard.index
                        Layout.fillWidth: true
                        implicitHeight: headerRow.implicitHeight + 2 * theme.spaceXl
                        hoverEnabled: true
                        focusPolicy: Qt.StrongFocus
                        Accessible.role: Accessible.Button
                        Accessible.name: pane.versionDate(versionCard.modelData.at)
                        Accessible.description: versionSummary.text
                        onClicked: {
                            const opening = !versionCard.open
                            pane.openVersion = opening ? versionCard.key : ""
                            if (opening && versionCard.pending) {
                                main.loadHistoryVersion(versionCard.modelData.version)
                            }
                        }

                        background: Rectangle {
                            radius: theme.radiusL
                            color: versionHeader.hovered ? theme.midlight : "transparent"
                            border.width: versionHeader.activeFocus ? 1 : 0
                            border.color: theme.highlight
                        }
                        contentItem: Item {
                            implicitHeight: headerRow.implicitHeight

                            RowLayout {
                                id: headerRow
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceXl
                                anchors.right: parent.right
                                anchors.rightMargin: theme.spaceXl
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: theme.spaceM

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceXxs

                                    Label {
                                        objectName: "versionDate:" + versionCard.index
                                        Layout.fillWidth: true
                                        text: pane.versionDate(versionCard.modelData.at)
                                        elide: Text.ElideRight
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        font.weight: Font.DemiBold
                                    }
                                    Label {
                                        id: versionSummary
                                        objectName: "versionSummary:" + versionCard.index
                                        Layout.fillWidth: true
                                        text: versionCard.changed ? qsTr("Different from now: %1").arg(versionCard.modelData.differs.join(", ")) : qsTr("Same as now")
                                        wrapMode: Text.WordWrap
                                        color: versionCard.changed ? theme.warning : theme.placeholderText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                                Icon {
                                    name: versionCard.open ? "chevronDown" : "chevronRight"
                                    color: theme.placeholderText
                                }
                            }
                        }
                    }

                    Label {
                        objectName: "versionLoading:" + versionCard.index
                        visible: versionCard.open && versionCard.pending && versionCard.loadError.length === 0
                        Layout.fillWidth: true
                        Layout.margins: theme.spaceXl
                        text: qsTr("Loading…")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }

                    RowLayout {
                        objectName: "versionError:" + versionCard.index
                        visible: versionCard.open && versionCard.pending && versionCard.loadError.length > 0
                        Layout.fillWidth: true
                        Layout.leftMargin: theme.spaceXl
                        Layout.rightMargin: theme.spaceM
                        Layout.bottomMargin: theme.spaceM
                        spacing: theme.spaceM

                        Label {
                            Layout.fillWidth: true
                            text: versionCard.loadError
                            wrapMode: Text.WordWrap
                            color: theme.danger
                            font.pixelSize: theme.fontSmall
                        }
                        OverlayButton {
                            objectName: "versionRetry:" + versionCard.index
                            variant: "quiet"
                            text: qsTr("Try again")
                            onClicked: main.loadHistoryVersion(versionCard.modelData.version)
                        }
                    }

                    Repeater {
                        model: versionCard.open && !versionCard.pending ? versionCard.modelData.fields : []

                        Item {
                            id: versionField
                            required property var modelData
                            property bool shown: false
                            readonly property string label: modelData.differs ? qsTr("%1 · was this").arg(modelData.label) : modelData.label
                            objectName: "versionField:" + modelData.name
                            Layout.fillWidth: true
                            implicitHeight: versionLine.implicitHeight + 2 * theme.spaceL

                            Rectangle {
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceXl
                                anchors.right: parent.right
                                height: 1
                                color: theme.mid
                            }

                            RowLayout {
                                id: versionLine
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceXl
                                anchors.right: parent.right
                                anchors.rightMargin: theme.spaceS
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: theme.spaceXs

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceXxs

                                    Label {
                                        Layout.fillWidth: true
                                        text: versionField.label
                                        elide: Text.ElideRight
                                        color: versionField.modelData.differs ? theme.warning : theme.placeholderText
                                        font.pixelSize: theme.fontCaption
                                    }
                                    Label {
                                        objectName: "versionValue:" + versionField.modelData.name
                                        Layout.fillWidth: true
                                        text: versionField.modelData.secret && !versionField.shown ? versionField.modelData.masked : versionField.modelData.shown.length > 0 ? versionField.modelData.shown : qsTr("Not set")
                                        textFormat: Text.PlainText
                                        wrapMode: versionField.modelData.multiline ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
                                        elide: versionField.modelData.multiline ? Text.ElideNone : Text.ElideRight
                                        color: theme.windowText
                                        font.family: versionField.modelData.secret ? "monospace" : Qt.application.font.family
                                        font.pixelSize: theme.fontBody
                                    }
                                }
                                OverlayButton {
                                    objectName: "versionShow:" + versionField.modelData.name
                                    visible: versionField.modelData.secret
                                    variant: "quiet"
                                    Layout.preferredWidth: theme.controlHeight
                                    iconName: versionField.shown ? "eyeOff" : "eye"
                                    onClicked: versionField.shown = !versionField.shown
                                    hint: versionField.shown ? qsTr("Hide %1").arg(versionField.modelData.label) : qsTr("Show %1").arg(versionField.modelData.label)
                                }
                                OverlayButton {
                                    id: versionCopy
                                    objectName: "versionCopy:" + versionField.modelData.name
                                    variant: "quiet"
                                    Layout.preferredWidth: theme.controlHeight
                                    iconName: "copy"
                                    onClicked: {
                                        main.api.copyValue(versionField.modelData.value, qsTr("%1 copied for 15 seconds.").arg(versionField.modelData.label), 0, versionField.modelData.secret)
                                        versionCopy.confirm()
                                    }
                                    hint: qsTr("Copy %1").arg(versionField.modelData.label)
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: versionCard.open && versionCard.changed
                        Layout.fillWidth: true
                        Layout.leftMargin: theme.spaceXl
                        Layout.preferredHeight: 1
                        color: theme.mid
                    }
                    OverlayButton {
                        objectName: "restoreVersion:" + versionCard.modelData.version.m
                        visible: versionCard.open && versionCard.changed
                        Layout.margins: theme.spaceM
                        variant: "quiet"
                        iconName: "history"
                        text: qsTr("Restore this version")
                        onClicked: {
                            restoreVersionConfirm.version = versionCard.modelData.version
                            restoreVersionConfirm.entryTitle = (versionCard.modelData.fields.find(field => field.name === "title") || { "value": main.detailsEntry.title || "" }).value
                            restoreVersionConfirm.when = pane.versionDate(versionCard.modelData.at)
                            restoreVersionConfirm.open()
                        }
                    }
                }
            }
        }

        EmptyState {
            objectName: "historyEmpty"
            visible: pane.history !== null && pane.history.length === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            title: qsTr("No earlier versions yet")
            text: qsTr("When you change this entry, the values it had before are kept here.")
        }
        EmptyState {
            objectName: "historyErrorState"
            visible: pane.history === null && main.historyError.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            title: qsTr("Could not load")
            text: main.historyError
            actionText: qsTr("Try again")
            actionObjectName: "historyRetryButton"
            onActionTriggered: main.openHistory()
        }
        Item {
            visible: pane.history === null && main.historyError.length === 0
            Layout.fillHeight: true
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
        onGenerateRequested: {}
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
        onAccepted: main.cancelEditor()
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
