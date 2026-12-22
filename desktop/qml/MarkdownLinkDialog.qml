import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    property var link: ({ "target": "", "shown": "", "open": false })
    signal openRequested(string target)
    signal copyRequested(string target)
    objectName: "markdownLinkDialog"
    title: link.open ? qsTr("Open link?") : qsTr("Link")
    acceptText: link.open ? qsTr("Open") : qsTr("Copy")
    rejectText: qsTr("Cancel")
    acceptObjectName: link.open ? "markdownLinkOpen" : "markdownLinkCopy"
    rejectObjectName: "markdownLinkCancel"
    onAccepted: link.open ? openRequested(link.target) : copyRequested(link.target)

    function show(found) {
        link = found
        open()
    }

    TesseraPalette { id: theme }

    Label {
        objectName: "markdownLinkTarget"
        Layout.fillWidth: true
        text: dialog.link.shown
        textFormat: Text.PlainText
        wrapMode: Text.WrapAnywhere
        maximumLineCount: 3
        elide: Text.ElideRight
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
}
