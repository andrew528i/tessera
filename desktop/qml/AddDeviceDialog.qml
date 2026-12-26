import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    required property var main
    property string mode: "code"
    property string scanError: ""
    property bool scanBusy: false
    readonly property var guest: main.guest
    readonly property string state: guest ? guest.state : ""
    readonly property string shown: guest ? "guest" : main.joiningResult.length > 0 ? "joined" : main.tellingNetwork ? "network" : mode
    readonly property bool finished: state === "joined" || shown === "joined"
    readonly property var added: finished ? main.devices.find(device => device.fingerprint === main.joinedFingerprint) || null : null
    readonly property var twin: added && added.twin ? main.devices.find(device => device.fingerprint === added.twin) || null : null
    property bool twinKept: false
    property string twinRemoved: ""
    property string twinProblem: ""
    property var twinLeaving: null
    readonly property bool ended: finished || state === "taken" || state === "cancelled" || state === "expired" || state === "declined"
    readonly property string obstacle: guest && guest.obstacle ? guest.obstacle : ""
    readonly property bool silent: obstacle === "no-answer" || obstacle === "other-network"
    readonly property real room: dialog.parent ? dialog.parent.height : 600
    objectName: "addDeviceDialog"
    visible: main.addDeviceOpen
    preferredWidth: 520
    onClosed: {
        if (main.addDeviceOpen) {
            main.closeAddDevice()
        }
    }
    onVisibleChanged: if (visible) again()

    function again() {
        mode = "code"
        scanError = ""
        scanBusy = false
        linkField.text = ""
        cameraScanner.problem = ""
        twinKept = false
        twinRemoved = ""
        twinProblem = ""
        twinLeaving = null
    }
    function expect(text) {
        const link = text.trim()
        if (scanBusy) {
            return
        }
        if (link.length === 0) {
            scanError = qsTr("Paste the link from the new device first")
            linkField.field.forceActiveFocus()
            return
        }
        scanError = ""
        scanBusy = true
        main.api.guestExpect(link)
    }
    function scanned(text) {
        const code = text.toLowerCase()
        if (code.indexOf("tessera://pair?") === 0) {
            cameraScanner.problem = qsTr("This device already has a vault. Scan the code that Tessera shows on the new device.")
        } else if (code.indexOf("tessera://join/") !== 0) {
            cameraScanner.problem = qsTr("This is not a Tessera code.")
        } else {
            expect(text)
        }
    }

    TesseraPalette { id: theme }

    Connections {
        target: dialog.main
        function onDevicesChanged() {
            const leaving = dialog.twinLeaving
            if (leaving && !dialog.main.devices.some(device => device.fingerprint === leaving.fingerprint)) {
                dialog.twinRemoved = leaving.name
                dialog.twinLeaving = null
            }
        }
        function onLastErrorChanged() {
            if (dialog.twinLeaving && dialog.main.lastError.length > 0) {
                dialog.twinProblem = dialog.main.lastError
                dialog.twinLeaving = null
            }
        }
        function onGuestAnswered(error) {
            dialog.scanBusy = false
            dialog.scanError = error
            cameraScanner.problem = error
        }
    }
    Timer {
        interval: 700
        repeat: true
        running: dialog.visible && dialog.guest !== null && (!dialog.ended || (dialog.state === "joined" && dialog.guest.reached === null))
        onTriggered: dialog.main.api.guestStatus()
    }

    Flickable {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(addColumn.implicitHeight, dialog.room - 2 * theme.spaceHuge - 2 * theme.dialogPadding)
        contentWidth: width
        contentHeight: addColumn.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: TesseraScrollBar {}

        ColumnLayout {
            id: addColumn
            width: parent.width
            spacing: theme.spaceL

            Label {
                objectName: "addDeviceTitle"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: {
                    const name = dialog.guest ? dialog.guest.name : ""
                    switch (dialog.obstacle) {
                    case "no-network": return qsTr("This computer is not connected to a network")
                    case "other-network": return qsTr("The new device seems to be in another network")
                    case "no-answer": return qsTr("The new device does not answer")
                    }
                    switch (dialog.state) {
                    case "asking": return qsTr("Add “%1” to your vault?").arg(name)
                    case "connecting": return name.length > 0 ? qsTr("Connecting to %1…").arg(name) : qsTr("Connecting to the new device…")
                    case "unreachable": return name.length > 0 ? qsTr("%1 cannot be reached").arg(name) : qsTr("The new device cannot be reached")
                    case "copying": return qsTr("Copying your vault to %1…").arg(name)
                    case "joined": return qsTr("%1 was added").arg(name)
                    case "taken": return qsTr("Another device already used this code")
                    case "cancelled": return qsTr("%1 stopped waiting").arg(name)
                    case "lost": return qsTr("The connection to %1 was lost").arg(name)
                    case "expired": return qsTr("The code has expired")
                    case "declined": return qsTr("%1 was not added").arg(name)
                    default: return main.joiningResult.length > 0 ? main.joiningResult : qsTr("Add a device")
                    }
                }
                color: dialog.finished ? theme.synced : theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
            }

            NetworkStep {
                objectName: "addDeviceNetworkMode"
                visible: dialog.shown === "network"
                main: dialog.main
                onUnderstood: main.networkUnderstood()
            }

            ColumnLayout {
                visible: dialog.shown === "code"
                Layout.fillWidth: true
                spacing: theme.spaceL
                Label {
                    objectName: "addDeviceInstruction"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Open Tessera on the new device, choose “I already use Tessera on another device” and scan this code.")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                NetworkNote { main: dialog.main; objectName: "addDeviceNetwork" }
                Item {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: main.invite !== null ? addQr.width : addQr.limit
                    Layout.preferredHeight: Layout.preferredWidth
                    visible: !main.listenFailed
                    QrCode {
                        id: addQr
                        anchors.centerIn: parent
                        visible: main.invite !== null
                        codeObjectName: "addDeviceQr"
                        name: qsTr("Pairing code")
                        rows: main.invite !== null && main.api ? main.api.qrMatrix(main.invite.link) : ""
                        limit: Math.min(330, Math.max(200, dialog.room - 340))
                    }
                    TesseraBusyIndicator {
                        visible: main.invite === null
                        running: visible
                        anchors.centerIn: parent
                        width: 28
                        height: 28
                    }
                }
                RowLayout {
                    visible: main.listenFailed
                    Layout.fillWidth: true
                    spacing: theme.spaceM
                    Label {
                        objectName: "addDeviceListenError"
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: main.lastError.length > 0 ? main.lastError : qsTr("Could not check the connection setting")
                        color: theme.danger
                        font.pixelSize: theme.fontSmall
                    }
                    OverlayButton { objectName: "addDeviceListenRetry"; compact: true; text: qsTr("Retry"); onClicked: main.refreshListen() }
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Both devices need to be on the same network. The code renews itself and works for one device.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: theme.mid }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Does the new device show a code itself?")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: theme.spaceM
                    OverlayButton {
                        objectName: "addDeviceScan"
                        visible: main.camera.present === true
                        iconName: "camera"
                        text: qsTr("Scan it with the camera")
                        onClicked: dialog.mode = "camera"
                    }
                    OverlayButton {
                        objectName: "addDeviceUseLink"
                        text: qsTr("Use a link")
                        onClicked: {
                            dialog.mode = "link"
                            Qt.callLater(() => linkField.field.forceActiveFocus())
                        }
                    }
                }
            }

            CameraScanner {
                id: cameraScanner
                objectName: "addDeviceCamera"
                main: dialog.main
                visible: dialog.shown === "camera"
                active: dialog.visible && dialog.shown === "camera"
                Layout.fillWidth: true
                limit: Math.max(170, Math.min(300, dialog.room - 320))
                instruction: qsTr("Show the code on the screen of the new device to this camera.")
                onScanned: text => dialog.scanned(text)
            }

            ColumnLayout {
                visible: dialog.shown === "link"
                Layout.fillWidth: true
                spacing: theme.spaceL
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("The new device shows its link after “I already use Tessera on another device” → “Use a link”.")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                LabeledField {
                    id: linkField
                    objectName: "guestLink"
                    label: qsTr("Link from the new device")
                    error: dialog.scanError
                    onAccepted: dialog.expect(text)
                    onEdited: dialog.scanError = ""
                }
                OverlayButton {
                    objectName: "guestLinkSubmit"
                    variant: "primary"
                    Layout.fillWidth: true
                    enabled: !dialog.scanBusy
                    text: qsTr("Continue")
                    onClicked: dialog.expect(linkField.text)
                }
                Rectangle { visible: main.invite !== null; Layout.fillWidth: true; Layout.topMargin: theme.spaceS; Layout.bottomMargin: theme.spaceS; implicitHeight: 1; color: theme.mid }
                RowLayout {
                    visible: main.invite !== null
                    Layout.fillWidth: true
                    spacing: theme.spaceXl
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Or give the link of this vault to the new device")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontBody
                    }
                    OverlayButton {
                        objectName: "copyPairingLink"
                        iconName: "copy"
                        text: confirmed ? qsTr("Copied") : qsTr("Copy link")
                        onClicked: {
                            main.api.copyValue(main.invite.link, qsTr("Copied"), 0, true)
                            confirm()
                        }
                    }
                }
            }

            RowLayout {
                visible: dialog.shown === "guest"
                Layout.fillWidth: true
                spacing: theme.spaceXl
                DeviceIcon {
                    visible: dialog.guest !== null
                    kind: dialog.guest && dialog.guest.kind === "mobile" ? "mobile" : "computer"
                    title: dialog.guest ? dialog.guest.name : ""
                    size: 40
                    Layout.alignment: Qt.AlignTop
                }
                Label {
                    objectName: "guestText"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: {
                        const name = dialog.guest ? dialog.guest.name : ""
                        if (dialog.obstacle === "no-network") {
                            return qsTr("Connect it to the same network as the new device. The code stays scanned, and Tessera goes on by itself.")
                        }
                        if (dialog.silent) {
                            return qsTr("Check that both are in the same network. Tessera keeps trying and goes on by itself.")
                        }
                        switch (dialog.state) {
                        case "asking": return dialog.guest.kind === "mobile" ? qsTr("This phone gets a copy of everything in your vault. Add it only if it is yours and you see it in front of you.")
                            : qsTr("This computer gets a copy of everything in your vault. Add it only if it is yours and you see it in front of you.")
                        case "unreachable": return (dialog.guest.known ? qsTr("%1 is already in your vault.").arg(name) + " " : "")
                            + qsTr("Connect both devices to the same network, not to a guest one, and turn off VPN on both. Tessera keeps trying.")
                        case "connecting":
                        case "copying": return qsTr("Keep both devices on and Tessera open on them.")
                        case "joined": return qsTr("Enter your master password on %1 to open the vault there.").arg(name)
                        case "taken": return qsTr("If that was not you, choose Start over on the new device and scan its new code.")
                        case "cancelled": return qsTr("Open the code on the new device again and scan it.")
                        case "lost": return qsTr("Tessera tries again by itself. Keep both devices on and on the same network.")
                        case "expired": return qsTr("Scan the code that the new device shows now.")
                        default: return ""
                        }
                    }
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                }
                TesseraBusyIndicator {
                    visible: dialog.state === "connecting" || dialog.state === "copying" || dialog.state === "unreachable" || dialog.state === "lost"
                    running: visible
                    Layout.preferredWidth: 24
                    Layout.preferredHeight: 24
                }
            }
            ColumnLayout {
                objectName: "guestReasons"
                visible: dialog.shown === "guest" && dialog.silent
                Layout.fillWidth: true
                spacing: theme.spaceS
                Repeater {
                    model: {
                        const here = dialog.guest && dialog.guest.vpn ? [qsTr("This computer uses a VPN, turn it off for a moment")] : []
                        const network = [qsTr("One of them uses another Wi-Fi, a guest network or mobile data")]
                        const rest = [qsTr("The new device uses a VPN")].concat(dialog.obstacle === "no-answer" ? [qsTr("A firewall on the new computer blocks the connection")] : [])
                        return dialog.obstacle === "no-answer" ? here.concat(network, rest) : network.concat(here, rest)
                    }
                    delegate: RowLayout {
                        id: reason
                        required property string modelData
                        readonly property string text: modelData
                        Layout.fillWidth: true
                        spacing: theme.spaceM
                        Label { Layout.alignment: Qt.AlignTop; text: "•"; color: theme.windowText; font.pixelSize: theme.fontBody; Accessible.ignored: true }
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: reason.text; color: theme.windowText; font.pixelSize: theme.fontBody }
                    }
                }
            }
            Label {
                objectName: "joinedText"
                visible: dialog.shown === "joined"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Enter your master password on the new device to open the vault there.")
                color: theme.placeholderText
                font.pixelSize: theme.fontBody
            }

            Label {
                objectName: "guestBlocked"
                visible: dialog.state === "joined" && dialog.guest.reached === false
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: dialog.guest ? qsTr("Its firewall keeps other devices out. %1 shows how to open it.").arg(dialog.guest.name) : ""
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
            ColumnLayout {
                objectName: "twinQuestion"
                visible: dialog.twinRemoved.length > 0 || dialog.twin !== null && !dialog.twinKept
                Layout.fillWidth: true
                spacing: theme.spaceL
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: theme.mid }
                Label {
                    objectName: "twinText"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: dialog.twinRemoved.length > 0 ? qsTr("The old entry “%1” was removed.").arg(dialog.twinRemoved)
                        : qsTr("There was already a “%1” in your vault. Is it the same device, set up again?").arg(dialog.twin ? dialog.twin.name : "")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                Label {
                    objectName: "twinProblem"
                    visible: dialog.twinProblem.length > 0 && dialog.twinRemoved.length === 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: dialog.twinProblem
                    color: theme.danger
                    font.pixelSize: theme.fontSmall
                }
                Flow {
                    visible: dialog.twinRemoved.length === 0
                    Layout.fillWidth: true
                    spacing: theme.spaceM
                    OverlayButton {
                        objectName: "twinRemove"
                        text: qsTr("Yes, remove the old entry")
                        enabled: dialog.twinLeaving === null
                        onClicked: {
                            dialog.twinProblem = ""
                            main.lastError = ""
                            dialog.twinLeaving = dialog.twin
                            main.api.removeDevice(dialog.twin.fingerprint)
                        }
                    }
                    OverlayButton { objectName: "twinKeep"; variant: "quiet"; text: qsTr("No, keep both"); enabled: dialog.twinLeaving === null; onClicked: dialog.twinKept = true }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: theme.spaceXs
                spacing: theme.spaceM
                OverlayButton {
                    objectName: "addDeviceBack"
                    visible: dialog.shown === "camera" || dialog.shown === "link"
                    iconName: "back"
                    text: qsTr("Back")
                    onClicked: dialog.mode = "code"
                }
                Item { Layout.fillWidth: true }
                OverlayButton {
                    objectName: "guestAgain"
                    visible: dialog.state === "taken" || dialog.state === "cancelled" || dialog.state === "expired" || dialog.state === "declined"
                    text: qsTr("Start again")
                    onClicked: { main.dropGuest(); dialog.again() }
                }
                OverlayButton {
                    objectName: "cancelAddDevice"
                    variant: dialog.ended ? "primary" : "normal"
                    text: dialog.ended ? qsTr("Done") : dialog.state === "asking" ? qsTr("Do not add") : qsTr("Cancel")
                    onClicked: main.closeAddDevice()
                }
                OverlayButton {
                    objectName: "guestAllow"
                    visible: dialog.state === "asking"
                    variant: "primary"
                    text: qsTr("Add")
                    onClicked: main.api.guestAnswer(true)
                }
            }
        }
    }
}
