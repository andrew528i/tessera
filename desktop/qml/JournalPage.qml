import QtQuick

Item {
    id: page
    required property var main
    readonly property alias view: activityView

    TesseraPalette { id: theme }

    Activity {
        id: activityView
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        objectName: "mainActivity"
        busy: main.loading
        embedded: true
        dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
        onCloseRequested: main.selectSection("passwords")
        onImportRequested: main.showImportSources()
        onActivityRequested: main.api.loadActivity()
        onUndoPreviewRequested: id => main.api.undoPreview(id)
        onUndoImportRequested: id => main.api.undoImport(id)
    }
}
