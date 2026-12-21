import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: recoverDialog
    required property var main
    property alias password: recoverPassword.text
    visible: main.recoverOpen
    title: qsTr("Recover changes")
    modal: true
    x: Math.round((main.width - width) / 2)
    y: Math.round((main.height - height) / 2)
    width: 420
    contentItem: ColumnLayout {
        spacing: theme.spaceL
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("The master password was changed on two devices at the same moment. Some changes on this computer were saved under the other password. Enter it once to bring them back.")
            color: theme.windowText
            font.pixelSize: theme.fontSmall
        }
        LabeledField { id: recoverPassword; objectName: "recoverPassword"; label: qsTr("The other master password"); secret: true }
        Label { visible: main.recoverError.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.recoverError; color: theme.danger; font.pixelSize: theme.fontSmall }
        RowLayout {
            spacing: theme.spaceM
            Item { Layout.fillWidth: true }
            OverlayButton { objectName: "recoverLater"; text: qsTr("Later"); onClicked: { main.recoverOpen = false; recoverPassword.text = "" } }
            OverlayButton { objectName: "recoverSubmit"; variant: "primary"; enabled: recoverPassword.text.length > 0; text: qsTr("Recover"); onClicked: main.submitRecovery() }
        }
    }
    onClosed: { main.recoverOpen = false; recoverPassword.text = ""; main.recoverError = "" }

    TesseraPalette { id: theme }
}
