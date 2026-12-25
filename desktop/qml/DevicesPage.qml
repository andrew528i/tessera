import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    TesseraPalette { id: theme }

    function recentlySeen(device) {
        if (!device.seen || (main.status.offline || []).indexOf(device.name) >= 0) {
            return false
        }
        const now = main.status.now ? Number(main.status.now) : Date.now()
        return now - Number(device.seen) <= 5 * 60 * 1000
    }
    function lastContact(device) {
        if (device.this) {
            return qsTr("This computer")
        }
        if (page.recentlySeen(device)) {
            return qsTr("Online now")
        }
        const heard = device.last_seen || device.seen
        if (heard) {
            return qsTr("Synced %1").arg(main.timeAgo(heard))
        }
        return qsTr("Not synced with this computer yet")
    }
    function deviceStatus(device) {
        return page.lastContact(device) + "  ·  " + (device.release ? qsTr("Version %1").arg(device.release) : qsTr("Older version"))
    }
    function silentFor(device) {
        if (!device.last_seen) {
            return qsTr("Not seen for a long time")
        }
        const now = main.status.now ? Number(main.status.now) : Date.now()
        const days = Math.max(1, Math.floor((now - Number(device.last_seen)) / (24 * 60 * 60 * 1000)))
        return qsTr("Not seen for %n days", "", days)
    }
    function deviceWarning(device) {
        if (device.this) {
            return ""
        }
        return [
            device.behind || device.outdated ? qsTr("Needs an update") : "",
            device.silent ? page.silentFor(device) : ""
        ].filter(part => part.length > 0).join("  ·  ")
    }

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.cardGap
        PageHeader {
            title: qsTr("Devices")
            OverlayButton { objectName: "addDeviceButton"; variant: "primary"; iconName: "plus"; text: qsTr("Add a device"); enabled: main.status.hidden !== true; onClicked: main.openAddDevice() }
        }
        Label {
            objectName: "addDeviceReason"
            visible: main.status.hidden === true
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Open the vault with the master password to add a device")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Every device keeps a full encrypted copy of the vault and syncs with the others. Any device can add a new one, even if all the others are lost.")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        FirewallNote { main: page.main; Layout.fillWidth: true }
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: theme.spaceXs

            ColumnLayout {
                anchors.left: parent.left
                anchors.right: parent.right
                height: Math.min(parent.height, implicitHeight)
                spacing: theme.spaceS
                Label {
                    objectName: "devicesCount"
                    visible: main.devicesLoaded && !main.devicesFailed && main.devices.length > 0
                    text: main.devices.length === 1 ? qsTr("1 device in this vault") : qsTr("%1 devices in this vault").arg(main.devices.length)
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                    font.weight: Font.DemiBold
                }
                Rectangle {
                    id: devicesCard
                    visible: main.devicesLoaded && !main.devicesFailed && main.devices.length > 0
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 64
                    Layout.preferredHeight: devicesList.contentHeight
                    Layout.maximumHeight: Math.max(64, devicesList.contentHeight)
                    onHeightChanged: devicesList.forceLayout()
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid

                    ListView {
                        id: devicesList
                        objectName: "devicesList"
                        anchors.fill: parent
                        clip: true
                        ScrollBar.vertical: TesseraScrollBar { parent: devicesCard; x: parent.width + theme.spaceXs; height: parent.height }
                        spacing: 0
                        model: main.devices
                        delegate: Rectangle {
                            id: deviceRow
                            required property var modelData
                            required property int index
                            objectName: "deviceRow:" + modelData.name
                            readonly property string warning: page.deviceWarning(modelData)
                            width: devicesList.width
                            height: Math.max(64, rowContent.implicitHeight + 2 * theme.spaceXl)
                            color: "transparent"

                            RowLayout {
                                id: rowContent
                                anchors.fill: parent
                                anchors.leftMargin: theme.spaceXxl
                                anchors.rightMargin: theme.spaceXl
                                spacing: theme.spaceL

                                DeviceIcon {
                                    kind: modelData.kind === "mobile" ? "mobile" : "computer"
                                    title: modelData.name
                                    size: 32
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceXxs
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData.name
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        objectName: "deviceStatus:" + modelData.name
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: page.deviceStatus(modelData)
                                        color: !modelData.this && page.recentlySeen(modelData) ? theme.synced : theme.placeholderText
                                        font.pixelSize: theme.fontSmall
                                    }
                                    Label {
                                        objectName: "deviceWarning:" + modelData.name
                                        visible: text.length > 0
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: deviceRow.warning
                                        color: theme.warningText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                                OverlayButton { objectName: "renameDevice:" + modelData.name; compact: true; text: qsTr("Rename"); onClicked: main.startRenameDevice(modelData) }
                                OverlayButton { objectName: "removeDevice:" + modelData.name; visible: !modelData.this; compact: true; variant: "danger"; text: qsTr("Remove"); onClicked: main.startRemoveDevice(modelData) }
                            }
                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                height: 1
                                color: theme.mid
                                visible: index < main.devices.length - 1
                            }
                        }
                    }
                }
            }

            TesseraBusyIndicator {
                objectName: "devicesLoading"
                visible: !main.devicesLoaded
                running: !main.devicesLoaded
                anchors.centerIn: parent
                width: 24
                height: 24
            }

            EmptyState {
                visible: main.devicesLoaded && !main.devicesFailed && main.devices.length === 0
                anchors.fill: parent
                text: qsTr("No devices yet")
            }

            ColumnLayout {
                visible: main.devicesLoaded && main.devicesFailed
                anchors.centerIn: parent
                spacing: theme.spaceL
                Label {
                    objectName: "devicesError"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: main.lastError.length > 0 ? main.lastError : qsTr("The device list could not be loaded")
                    color: theme.danger
                    font.pixelSize: theme.fontBody
                }
                OverlayButton {
                    objectName: "devicesRetry"
                    Layout.alignment: Qt.AlignHCenter
                    variant: "primary"
                    text: qsTr("Retry")
                    onClicked: main.refreshDevices()
                }
            }
        }
    }

    AddDeviceDialog {
        main: page.main
    }

    RenameDeviceDialog {
        main: page.main
    }

    RemoveDeviceDialog {
        main: page.main
    }
}
