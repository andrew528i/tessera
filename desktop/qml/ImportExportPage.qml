import QtQuick

Item {
    id: page
    required property var main
    readonly property alias view: importExportView

    ImportExport {
        id: importExportView
        maxHeight: parent.height
        objectName: "mainImportExport"
        hiddenSpace: main.status.hidden === true
        width: importExportView.onboarding || importExportView.embedded ? Math.min(importExportView.columnWidth, parent.width - (importExportView.onboarding ? 32 : 0)) : parent.width
        height: implicitHeight
        x: importExportView.onboarding || importExportView.embedded ? Math.round((parent.width - width) / 2) : 0
        y: importExportView.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
        busy: false
        sources: main.importSources
        embedded: true
        throttleSeconds: main.throttleSeconds
        throttleMessage: main.throttleMessage
        fileExists: path => main.api.fileExists(path)
        nextRequest: main.nextRequest
        onCloseRequested: main.selectSection("passwords")
        onNotify: message => main.showMessage(message, false)
        onPreviewRequested: (path, password, keyFile, request) => main.api.previewImport(path, password, keyFile, request)
        onRowPreviewRequested: (path, password, keyFile, key) => main.api.previewImportRow(path, password, keyFile, key)
        onVerifyRequested: password => main.api.verifyPassword(password)
        onImportRequested: (path, password, keyFile, placement, group) => main.api.importFile(path, password, keyFile, placement, group)
        onExportRequested: (password, path, request) => main.api.exportFile(password, path, request)
        onHealthRequested: {
            if (importExportView.onboarding) {
                importExportView.finishOnboarding()
            }
            main.selectSection("health")
        }
    }
}
