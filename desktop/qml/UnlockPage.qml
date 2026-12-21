import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    function clearPassword() { mainUnlockPassword.text = "" }

    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.topMargin: 16
        width: Math.min(360, parent.width)
        spacing: 10
        Label { text: qsTr("Unlock Tessera"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
        LabeledField { id: mainUnlockPassword; objectName: "mainUnlockPassword"; label: qsTr("Master password"); secret: true; function submit() { main.api.unlock(mainUnlockPassword.text) } }
        OverlayButton {
            objectName: "mainUnlockButton"
            variant: "primary"
            Layout.fillWidth: true
            Layout.preferredHeight: 36
            text: qsTr("Unlock")
            enabled: mainUnlockPassword.text.length > 0
            onClicked: main.api.unlock(mainUnlockPassword.text)
        }
    }
}
