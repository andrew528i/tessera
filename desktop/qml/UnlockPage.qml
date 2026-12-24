import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    readonly property string host: main.status.joinedThrough || ""
    readonly property real contentHeight: column.implicitHeight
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
        id: column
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
            text: page.host.length > 0 ? qsTr("Your vault is on this computer") : qsTr("Unlock Tessera")
            wrapMode: Text.WordWrap
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "joinedThrough"
            visible: page.host.length > 0
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: qsTr("Joined through %1. Enter the master password you use there.").arg(page.host)
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
        OverlayButton {
            objectName: "joinedStartOver"
            visible: page.host.length > 0
            variant: "quiet"
            compact: true
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Not yours? Start over")
            onClicked: { page.clearPassword(); main.api.joinLeave() }
        }
        Item { Layout.preferredHeight: theme.spaceXs }
        LabeledField {
            id: mainUnlockPassword
            objectName: "mainUnlockPassword"
            Layout.fillWidth: true
            label: qsTr("Master password")
            secret: true
            errorLine: false
            transform: Shake { id: unlockShake }
            error: main.status.vault && !main.status.unlocked ? main.lastError : ""
            onErrorChanged: {
                if (page.visible && error.length > 0) {
                    field.selectAll()
                    unlockShake.start()
                }
            }
            function submit() { page.submit() }
            onAccepted: page.submit()
            onEdited: if (main.lastError.length > 0) main.lastError = ""
        }
        Label {
            objectName: "unlockHint"
            Layout.fillWidth: true
            Layout.preferredHeight: implicitHeight
            readonly property bool failed: main.messageText.length === 0 && mainUnlockPassword.error.length > 0
            visible: main.messageText.length > 0 || main.throttleSeconds === 0
            opacity: main.messageText.length > 0 || failed || mainUnlockPassword.text.length === 0 ? 1 : 0
            Accessible.ignored: opacity === 0
            text: main.messageText.length > 0 ? main.messageText : failed ? mainUnlockPassword.error : qsTr("Enter your master password")
            color: failed ? theme.danger : main.messageText.length > 0 ? theme.windowText : theme.placeholderText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }
        Label { objectName: "mainUnlockThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: theme.fontSmall }
        OverlayButton {
            objectName: "mainUnlockButton"
            variant: "primary"
            Layout.fillWidth: true
            text: main.loading ? qsTr("Unlocking…") : qsTr("Unlock")
            enabled: mainUnlockPassword.text.length > 0 && !main.loading && !main.throttled
            onClicked: page.submit()
        }
        Label {
            objectName: "joinedListening"
            visible: page.host.length > 0
            Layout.fillWidth: true
            Layout.topMargin: theme.spaceS
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: qsTr("Your devices can now connect to this computer to stay in sync. You can change this in Settings.")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
    }

    function submit() {
        if (mainUnlockPassword.text.length > 0 && !main.loading && !main.throttled) {
            main.lastError = ""
            main.api.unlock(mainUnlockPassword.text)
        }
    }
}
