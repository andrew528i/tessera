import QtQuick

Item {
    id: page
    required property var main
    readonly property alias view: activityView

    Activity {
        id: activityView
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, 680)
        height: implicitHeight
        objectName: "mainActivity"
        busy: false
        embedded: true
        dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
        onCloseRequested: main.selectSection("passwords")
        onUndoPreviewRequested: id => main.api.undoPreview(id)
        onUndoImportRequested: id => main.api.undoImport(id)
    }
}
