import QtQuick

AppDialog {
    id: purgeDialog
    required property var main
    visible: main.purgePath.length > 0
    title: qsTr("Delete forever?")
    message: qsTr("This entry cannot be restored.")
    acceptText: qsTr("Delete forever")
    acceptVariant: "danger"
    rejectText: qsTr("Cancel")
    acceptObjectName: "purgeAccept"
    rejectObjectName: "purgeCancel"
    onAccepted: main.api.purgeEntry(main.purgePath)
    onClosed: main.purgePath = ""
}
