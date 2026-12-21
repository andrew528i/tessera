import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: pane
    required property var main
    function resetEditor() { editorForm.reset() }
    clip: true
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: theme.mid

    TesseraPalette { id: theme }

    Connections {
        target: pane.main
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
                editorForm.reloadValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected)
                main.reportEditorState()
                return
            }
            editorForm.start(entry && entry.path ? entry : {}, !(path && path.length > 0))
            editorForm.setValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected)
            if (path && path.length > 0) {
                editorForm.originalPath = path
                editorForm.creating = false
            }
        }
        function onEditorTotpRequested() {
            editorForm.setTotp(main.pendingEditorTotp, main.pendingEditorTotpReplace, main.pendingEditorTotpOld, main.pendingEditorTotpNew, main.pendingEditorTotpSite)
        }
    }

    ColumnLayout {
        id: detailsColumn
        objectName: "detailsColumn"
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceS : theme.spaceXl
        spacing: theme.spaceM
        visible: !main.editing && !main.creatingEntry

        RowLayout {
            objectName: "detailsTabs"
            Layout.fillWidth: true
            spacing: theme.spaceS
            visible: main.selectedPath.length > 0
            OverlayButton { objectName: "detailsTab"; variant: main.detailsTab === "details" ? "primary" : "quiet"; fontSize: 12; text: qsTr("Details"); enabled: main.selectedPath.length > 0; onClicked: main.detailsTab = "details" }
            OverlayButton { objectName: "historyTab"; variant: main.detailsTab === "history" ? "primary" : "quiet"; fontSize: 12; text: qsTr("History"); enabled: main.selectedPath.length > 0; onClicked: main.openHistory() }
            Item { Layout.fillWidth: true }
        }

        EntryDetails {
            id: detailsPanel
            objectName: "mainDetails"
            visible: main.detailsTab === "details" && main.selectedPath.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: false
            embedded: true
            maxFieldsHeight: 460
            entry: main.detailsEntry
            icon: main.detailsEntry.icon || ""
            fields: main.detailsFields
            attachments: main.detailsAttachments
            totpCode: main.detailsTotp
            expiresAt: main.detailsExpires
            ready: main.detailsLoaded
            fieldsLoaded: main.detailsLoaded
            loading: main.detailsLoading
            totpPeriod: main.detailsEntry.totpPeriod || 30
            cardFace: main.api.cardFace
            onCopyRequested: function(value, message, validUntil, sensitive) { main.api.copyValue(value, message, validUntil, sensitive) }
            onWebsiteOpenRequested: url => main.api.openUrl(url)
            onOpenRequested: main.api.openUrl(main.detailsEntry.url || "")
            onEditRequested: main.startEdit()
            onDeleteRequested: function(path) { main.deleteSelected() }
            onRefreshRequested: main.api.loadDetails(main.selectedPath, !!main.detailsEntry.hasTotp, true, main.detailsEntry.totpPeriod || 30)
            onPasskeyExportRequested: (path, password, file) => main.api.exportPasskey(path, password, file)
            onCloseRequested: main.selectedPath = ""
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: main.detailsTab === "details" && main.selectedPath.length > 0
        }

        ListView {
            id: historyList
            objectName: "historyList"
            visible: main.detailsTab === "history" && main.selectedPath.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: theme.spaceXs
            model: main.historyVersions
            delegate: Rectangle {
                required property var modelData
                width: historyList.width - 8
                height: 58
                radius: theme.radiusS
                color: theme.window
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: theme.spaceL
                    anchors.rightMargin: theme.spaceM
                    spacing: theme.spaceM
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: theme.spaceXxs
                        Label {
                            Layout.fillWidth: true
                            text: main.timeAgo(modelData.at)
                            color: theme.windowText
                            font.pixelSize: theme.fontSmall
                            elide: Text.ElideRight
                        }
                        Label {
                            Layout.fillWidth: true
                            text: modelData.fields.map(field => field.name).join(", ")
                            color: theme.placeholderText
                            font.pixelSize: theme.fontCaption
                            elide: Text.ElideRight
                        }
                    }
                    OverlayButton {
                        objectName: "restoreVersion:" + modelData.version.m
                        Layout.preferredHeight: 28
                        fontSize: 11
                        text: qsTr("Restore")
                        onClicked: { restoreVersionConfirm.version = modelData.version; restoreVersionConfirm.open() }
                    }
                }
            }
        }
        Label {
            visible: main.detailsTab === "history" && main.selectedPath.length > 0 && main.historyVersions.length === 0
            Layout.fillWidth: true
            text: qsTr("No older versions yet")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        Label {
            objectName: "detailsEmpty"
            visible: main.selectedPath.length === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            text: qsTr("Select an entry to see its details")
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
    }

    EntryForm {
        id: editorForm
        objectName: "mainEditor"
        visible: main.editing || main.creatingEntry
        anchors.centerIn: parent
        width: Math.min(parent.width - 24, 560)
        height: parent.height - 24
        iconSource: main.detailsEntry.icon || ""
        typedValue: (name, text) => main.api.typedValue(name, text)
        typedShown: (name, value) => main.api.typedShown(name, value)
        totpReplacement: (oldValue, newValue, site) => main.api ? main.api.totpReplacement(oldValue, newValue, site) : ""
        sshKeys: main.api.sshKeys
        groups: main.groupPaths.map(path => path.split("/").join(" / "))
        maxCardsHeight: 500
        onEdited: {}
        onSaveRequested: function(request) { main.api.saveEntryFrom("main", JSON.stringify(request)) }
        onGenerateRequested: {}
        onTotpCaptureRequested: main.api.captureEditorTotp("main", editorForm.originalPath, editorForm.title.trim(), editorForm.totpUri)
        onTotpDiscarded: {
            main.api.discardEditorTotp("main", editorForm.originalPath)
            main.showMessage(qsTr("The scanned code was not saved."), false)
        }
        onCancelRequested: main.cancelEditor()
        onCloseRequested: main.cancelEditor()
    }

    RestoreVersionDialog {
        id: restoreVersionConfirm
        main: pane.main
    }
}
