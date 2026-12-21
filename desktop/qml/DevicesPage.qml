import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    TesseraPalette { id: theme }

    function deviceStatus(device) {
        if (device.this) {
            return qsTr("This computer")
        }
        if (device.addresses && device.addresses.length > 0) {
            return qsTr("Online now")
        }
        if (device.seen) {
            return qsTr("Synced %1").arg(main.timeAgo(device.seen))
        }
        return qsTr("Not synced with this computer yet")
    }

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.spaceL
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            Label { text: qsTr("Devices"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold; Layout.fillWidth: true }
            OverlayButton { objectName: "addDeviceButton"; variant: "primary"; iconName: "plus"; text: qsTr("Add a device"); onClicked: main.openAddDevice() }
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Every device keeps a full encrypted copy and syncs with the others. Any of them can add a new device, even if all the rest are gone.")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: theme.spaceXs

            ColumnLayout {
                anchors.fill: parent
                spacing: theme.spaceS
                Label {
                    objectName: "devicesCount"
                    visible: main.devicesLoaded
                    text: main.devices.length > 0 ? qsTr("In this vault · %1").arg(main.devices.length) : qsTr("In this vault")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                    font.weight: Font.DemiBold
                }
                Rectangle {
                    visible: main.devices.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.max(64, Math.min(main.devices.length * 64, page.height - 160))
                    onHeightChanged: devicesList.forceLayout()
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true

                    ListView {
                        id: devicesList
                        objectName: "devicesList"
                        anchors.fill: parent
                        clip: true
                        ScrollBar.vertical: TesseraScrollBar {}
                        spacing: 0
                        model: main.devices
                        delegate: Rectangle {
                            required property var modelData
                            required property int index
                            objectName: "deviceRow:" + modelData.name
                            width: devicesList.width
                            height: 64
                            color: "transparent"

                            RowLayout {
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
                                        color: !modelData.this && modelData.addresses && modelData.addresses.length > 0 ? theme.synced : theme.placeholderText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                                OverlayButton { objectName: "renameDevice:" + modelData.name; compact: true; text: qsTr("Rename"); onClicked: main.startRenameDevice(modelData) }
                                OverlayButton { id: removeDeviceAction; objectName: "removeDevice:" + modelData.name; visible: !modelData.this; compact: true; variant: "danger"; text: qsTr("Remove"); onClicked: main.startRemoveDevice(modelData) }
                                Item { visible: modelData.this; Layout.preferredWidth: removeDeviceAction.implicitWidth; Layout.preferredHeight: 1 }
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
                Item { Layout.fillHeight: true }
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
                visible: main.devicesLoaded && main.devices.length === 0
                anchors.fill: parent
                text: qsTr("No devices yet")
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
