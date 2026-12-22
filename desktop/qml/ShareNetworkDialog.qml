import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    property string network: ""
    property string code: ""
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
        name: qsTr("Share network")
        rows: dialog.code
        limit: Math.min(280, Math.max(160, (dialog.parent ? dialog.parent.height : 600) - 300))
    }
    Label {
        Layout.alignment: Qt.AlignHCenter
        Layout.maximumWidth: shareCode.implicitWidth
        text: qsTr("Scan this code with the camera of another phone to join the network")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }
}
