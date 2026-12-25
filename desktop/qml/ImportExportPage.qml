import QtQuick

Item {
    id: page
    required property var main
    readonly property alias view: importExportView

    TesseraPalette { id: theme }

    ImportExport {
        id: importExportView
        maxHeight: parent.height
        objectName: "mainImportExport"
        hiddenSpace: main.status.hidden === true
        width: Math.min(importExportView.onboarding ? importExportView.columnWidth : theme.pageWidth, parent.width - (importExportView.onboarding ? 32 : 0))
        height: parent.height
        x: Math.round((parent.width - width) / 2)
        y: 0
        busy: main.loading
        sources: main.importSources
        embedded: true
        throttleSeconds: main.throttleSeconds
        throttleMessage: main.throttleMessage
        fileExists: path => main.api.fileExists(path)
        nextRequest: main.nextRequest
        onCloseRequested: main.backToSettings()
        onOnboardingFinished: main.selectSection("passwords")
        onNotify: message => main.showMessage(message, false)
        onPreviewRequested: (path, password, keyFile, request) => main.api.previewImport(path, password, keyFile, request)
        onRowPreviewRequested: (path, password, keyFile, key) => main.api.previewImportRow(path, password, keyFile, key)
        onVerifyRequested: password => main.api.verifyPassword(password)
        onImportRequested: (path, password, keyFile, placement, group, request) => main.api.importFile(path, password, keyFile, placement, group, request)
        onExportRequested: (password, path, request) => main.api.exportFile(password, path, request)
        onUndoPreviewRequested: id => main.api.undoPreview(id)
        onUndoImportRequested: id => main.api.undoImport(id)
        onEntryRequested: path => {
            importExportView.reset()
            main.showEntry(path)
        }
        onFileChooseRequested: (kind, title, name, request) => main.api.chooseFile(kind, title, name, request)
        onHealthRequested: {
            if (importExportView.onboarding) {
                importExportView.finishOnboarding()
            }
            main.selectSection("health")
        }
    }
}
