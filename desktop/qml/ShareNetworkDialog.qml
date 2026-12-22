import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    property string network: ""
    property string code: ""
    property real maxHeight: 0
    objectName: "shareNetworkDialog"
    title: qsTr("Share network")
    rejectText: qsTr("Close")
    rejectObjectName: "shareNetworkClose"
    onClosed: code = ""

    TesseraPalette { id: theme }

    Label {
        objectName: "shareNetworkName"
        Layout.fillWidth: true
        text: dialog.network
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        maximumLineCount: 2
        elide: Text.ElideRight
        color: theme.windowText
        font.pixelSize: theme.fontHeadline
        font.weight: Font.DemiBold
    }
    QrCode {
        id: shareCode
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: theme.spaceS
        Layout.bottomMargin: theme.spaceS
        codeObjectName: "shareNetworkCode"
        name: qsTr("QR code for %1").arg(dialog.network)
        rows: dialog.code
        limit: Math.min(280, Math.max(160, (dialog.maxHeight > 0 ? dialog.maxHeight : dialog.parent ? dialog.parent.height : 600) - 300))
    }
    Label {
        Layout.fillWidth: true
        text: qsTr("Scan this code with your phone's camera to join the network")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
}
