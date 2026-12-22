import QtQuick

Item {
    id: page
    required property var main
    readonly property alias view: activityView

    TesseraPalette { id: theme }

    function currentDeviceName() {
        const current = (main.devices || []).find(function (device) { return device && device.this })
        return current && current.name ? current.name : ""
    }

    Activity {
        id: activityView
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        objectName: "mainActivity"
        busy: false
        embedded: true
        currentDevice: page.currentDeviceName()
        dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
        onCloseRequested: main.selectSection("passwords")
        onImportRequested: main.selectSection("importExport")
        onUndoPreviewRequested: id => main.api.undoPreview(id)
        onUndoImportRequested: id => main.api.undoImport(id)
    }
}
