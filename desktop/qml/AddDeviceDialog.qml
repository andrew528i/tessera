import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    required property var main
    color: Qt.rgba(0, 0, 0, 0.55)

    TesseraPalette { id: theme }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(520, parent.width - 40)
        height: Math.min(parent.height - 24, addColumn.implicitHeight + 36)
        radius: 12
        color: theme.window
        border.width: 1
        border.color: theme.mid
        Flickable {
            anchors.fill: parent
            anchors.margins: 18
            contentWidth: width
            contentHeight: addColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            ColumnLayout {
            id: addColumn
            width: parent.width
            spacing: 10
            Label { text: main.joiningResult.length > 0 ? main.joiningResult : qsTr("Add a device"); color: main.joiningResult.length > 0 ? "#6fc28b" : theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold }
            RowLayout {
                visible: main.invite === null && !main.listen.enabled
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Other devices can reach this computer only while it accepts connections.")
                    color: theme.placeholderText
                    font.pixelSize: 12
                }
                OverlayButton {
                    objectName: "addDeviceListenToggle"
                    enabled: !main.listen.managed
                    text: main.listen.managed ? qsTr("Set by your system configuration") : qsTr("Let other devices connect")
                    onClicked: main.api.setListen(true)
                }
            }
            Label {
                visible: main.invite === null && main.listen.managed && !main.listen.enabled
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Set by your system configuration")
                color: theme.placeholderText
                font.pixelSize: 11
            }
            LabeledField { id: addName; objectName: "addDeviceName"; label: qsTr("Device name (optional)"); visible: main.invite === null; Layout.fillWidth: true }
            OverlayButton {
                objectName: "showCodeButton"
                visible: main.invite === null && main.listen.enabled
                variant: "primary"
                Layout.alignment: Qt.AlignLeft
                text: qsTr("Show code")
                onClicked: main.api.addDevice(addName.text)
            }
            Rectangle {
                visible: main.invite !== null
                Layout.alignment: Qt.AlignHCenter
                width: qrCanvas.width + 24
                height: qrCanvas.height + 24
                radius: 10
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
                text: qsTr("Scan it in Tessera on the other phone. On a computer run this while Tessera stays open here:")
                color: theme.placeholderText
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
            Rectangle {
                visible: main.invite !== null
                Layout.fillWidth: true
                Layout.preferredHeight: commandLabel.implicitHeight + 20
                radius: 7
                color: theme.base
                border.width: 1
                border.color: theme.mid
                Label {
                    id: commandLabel
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    text: main.invite !== null ? "tessera pair '" + main.invite.link + "'" : ""
                    color: theme.windowText
                    font.pixelSize: 11
                    font.family: "monospace"
                    wrapMode: Text.WrapAnywhere
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                }
            }
            RowLayout {
                visible: main.invite !== null
                Layout.fillWidth: true
                spacing: 8
                Label {
                    objectName: "inviteCountdown"
                    Layout.fillWidth: true
                    text: qsTr("Works once, %1:%2 left").arg(Math.floor(main.countdownSeconds / 60)).arg((main.countdownSeconds % 60 < 10 ? "0" : "") + (main.countdownSeconds % 60))
                    color: main.countdownSeconds <= 0 ? theme.warning : theme.placeholderText
                    font.pixelSize: 12
                }
                OverlayButton {
                    objectName: "copyPairingCommand"
                    fontSize: 11
                    text: qsTr("Copy command")
                    onClicked: main.api.copyValue("tessera pair '" + main.invite.link + "'", qsTr("Copied"), Date.now() / 1000 + 15, true)
                }
                OverlayButton { objectName: "cancelAddDevice"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
            }
            RowLayout {
                visible: main.invite === null
                spacing: 8
                OverlayButton { objectName: "cancelAddDeviceIdle"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
            }
            }
        }
    }
}
