import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    required property var main
    objectName: "addDeviceDialog"
    visible: main.addDeviceOpen
    preferredWidth: 520
    onClosed: {
        if (main.addDeviceOpen) {
            main.closeAddDevice()
        }
    }

    TesseraPalette { id: theme }

    Flickable {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(addColumn.implicitHeight, (dialog.parent ? dialog.parent.height : 600) - 2 * theme.spaceHuge - 2 * theme.dialogPadding)
        contentWidth: width
        contentHeight: addColumn.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: TesseraScrollBar {}

        ColumnLayout {
            id: addColumn
            width: parent.width
            spacing: theme.spaceL
            Label { text: main.joiningResult.length > 0 ? main.joiningResult : qsTr("Add a device"); color: main.joiningResult.length > 0 ? theme.synced : theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold; Layout.fillWidth: true; wrapMode: Text.WordWrap }
            Label {
                visible: main.invite === null
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("The new device has to be on the same network as this computer. It copies your whole vault from this computer, even if your other devices are off.")
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
            RowLayout {
                visible: main.invite === null && main.listenLoaded && !main.listen.enabled && !main.listen.managed
                Layout.fillWidth: true
                spacing: theme.spaceM
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Other devices cannot add themselves until this computer accepts connections.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                OverlayButton {
                    objectName: "addDeviceListenToggle"
                    text: qsTr("Let other devices connect")
                    onClicked: { if (!main.listen.enabled) main.temporaryListen = true; main.api.setListen(true, main.temporaryListen) }
                }
            }
            Label {
                visible: main.invite === null && main.listenLoaded && main.listen.managed && !main.listen.enabled
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Other devices cannot add themselves: set by your system configuration")
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            LabeledField {
                id: addName
                objectName: "addDeviceName"
                label: qsTr("Device name (optional)")
                visible: main.invite === null
                Layout.fillWidth: true
                onAccepted: if (main.listenLoaded && main.listen.enabled) main.api.addDevice(addName.text.trim())
            }
            RowLayout {
                visible: main.invite === null
                Layout.fillWidth: true
                spacing: theme.spaceM
                Item { Layout.fillWidth: true }
                OverlayButton { objectName: "cancelAddDeviceIdle"; variant: "quiet"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
                OverlayButton {
                    objectName: "showCodeButton"
                    variant: "primary"
                    enabled: main.listenLoaded && main.listen.enabled
                    text: qsTr("Show code")
                    onClicked: main.api.addDevice(addName.text.trim())
                }
            }
            RowLayout {
                visible: main.invite === null && main.listenFailed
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
                objectName: "showCodeHint"
                visible: main.invite === null && main.listenLoaded && !main.listen.enabled && !main.listen.managed && !main.wizardBusy
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Allow other devices to connect first")
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
            Rectangle {
                visible: main.invite !== null
                Layout.alignment: Qt.AlignHCenter
                width: qrCanvas.width + 24
                height: qrCanvas.height + 24
                radius: theme.radiusL
                color: "#ffffff"
                Item {
                    id: qrCanvas
                    objectName: "addDeviceQr"
                    anchors.centerIn: parent
                    property string rows: main.invite !== null && main.api ? main.api.qrMatrix(main.invite.link) : ""
                    property int side: rows.length > 0 ? rows.split("\n").length : 0
                    property int limit: Math.min(280, Math.max(180, main.height - 300))
                    property int cell: side > 0 ? Math.max(1, Math.floor(limit / side)) : 1
                    property var cells: {
                        const out = []
                        const lines = rows.length > 0 ? rows.split("\n") : []
                        for (let y = 0; y < lines.length; ++y) {
                            for (let x = 0; x < lines[y].length; ++x) {
                                if (lines[y][x] === "1") {
                                    out.push({ "x": x, "y": y })
                                }
                            }
                        }
                        return out
                    }
                    width: side * cell
                    height: side * cell
                    Accessible.role: Accessible.Graphic
                    Accessible.name: qsTr("Pairing code")
                    Repeater {
                        model: qrCanvas.cells
                        Rectangle {
                            required property var modelData
                            x: modelData.x * qrCanvas.cell
                            y: modelData.y * qrCanvas.cell
                            width: qrCanvas.cell
                            height: qrCanvas.cell
                            color: "#141619"
                        }
                    }
                }
            }
            Label {
                visible: main.invite !== null
                Layout.fillWidth: true
                text: qsTr("Scan it in Tessera on another device. On another computer run this while Tessera stays open here:")
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
                wrapMode: Text.WordWrap
            }
            Rectangle {
                visible: main.invite !== null
                Layout.fillWidth: true
                Layout.preferredHeight: commandLabel.implicitHeight + 20
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid
                Label {
                    id: commandLabel
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: theme.spaceL
                    anchors.rightMargin: theme.spaceL
                    text: main.invite !== null ? "tessera pair '" + main.invite.link + "'" : ""
                    color: theme.windowText
                    font.pixelSize: theme.fontCaption
                    font.family: "monospace"
                    wrapMode: Text.WrapAnywhere
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                }
            }
            RowLayout {
                visible: main.invite !== null
                Layout.fillWidth: true
                spacing: theme.spaceM
                Label {
                    objectName: "inviteCountdown"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Works once, %1:%2 left").arg(Math.floor(main.countdownSeconds / 60)).arg((main.countdownSeconds % 60 < 10 ? "0" : "") + (main.countdownSeconds % 60))
                    color: main.countdownSeconds <= 0 ? theme.warning : theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                OverlayButton {
                    objectName: "copyPairingCommand"
                    compact: true
                    text: qsTr("Copy command")
                    onClicked: main.api.copyValue("tessera pair '" + main.invite.link + "'", qsTr("Copied"), Date.now() / 1000 + 15, true)
                }
                OverlayButton { objectName: "cancelAddDevice"; variant: "primary"; text: qsTr("Done"); onClicked: main.closeAddDevice() }
            }
        }
    }
}
