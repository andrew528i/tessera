import QtQuick

AppDialog {
    id: dialog
    required property var main
    signal scanned(string text)
    objectName: "scanCodeDialog"
    title: qsTr("Scan a 2FA code")
    rejectText: qsTr("Cancel")
    rejectObjectName: "scanCodeCancel"
    preferredWidth: 480
    onOpened: scanner.problem = ""

    CameraScanner {
        id: scanner
        objectName: "totpCamera"
        main: dialog.main
        active: dialog.opened
        limit: Math.max(160, Math.min(300, (dialog.parent ? dialog.parent.height : 600) - 300))
        instruction: qsTr("Show the QR code of the website to this camera, for example on your phone or on paper.")
        onScanned: text => {
            if (text.trim().toLowerCase().indexOf("otpauth://totp/") !== 0) {
                problem = qsTr("This is not a 2FA code.")
                return
            }
            dialog.close()
            dialog.scanned(text)
        }
    }
}
