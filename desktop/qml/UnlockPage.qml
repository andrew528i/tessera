import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    function clearPassword() { mainUnlockPassword.text = "" }
    function focusField() {
        mainUnlockPassword.field.forceActiveFocus()
    }
    onVisibleChanged: if (visible) Qt.callLater(focusField)
    Connections {
        target: page.main
        ignoreUnknownSignals: true
        function onStatusChanged() {
            if (page.visible) {
                Qt.callLater(page.focusField)
            }
        }
    }

    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(380, parent.width - 2 * theme.spaceHuge)
        spacing: theme.spaceL
        Mark {
            objectName: "unlockMark"
            Layout.alignment: Qt.AlignHCenter
            size: 56
        }
        Label {
            objectName: "unlockTitle"
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("Unlock Tessera")
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
        }
        Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: qsTr("Unlock with your master password")
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
        Item { Layout.preferredHeight: theme.spaceXs }
        LabeledField {
            id: mainUnlockPassword
            objectName: "mainUnlockPassword"
            Layout.fillWidth: true
            label: qsTr("Master password")
            secret: true
            error: main.status.vault && !main.status.unlocked ? main.lastError : ""
            function submit() { page.submit() }
            onAccepted: page.submit()
        }
        Label {
            objectName: "unlockHint"
            Layout.fillWidth: true
            visible: mainUnlockPassword.text.length === 0
            text: qsTr("Enter your master password to unlock")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        OverlayButton {
            objectName: "mainUnlockButton"
            variant: "primary"
            Layout.alignment: Qt.AlignLeft
            text: qsTr("Unlock")
            enabled: mainUnlockPassword.text.length > 0
            onClicked: page.submit()
        }
    }

    function submit() {
        if (mainUnlockPassword.text.length > 0) {
            main.lastError = ""
            main.api.unlock(mainUnlockPassword.text)
        }
    }
}
