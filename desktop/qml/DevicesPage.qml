import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    TesseraPalette { id: theme }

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
            OverlayButton { objectName: "addDeviceButton"; variant: "primary"; text: qsTr("Add a device"); onClicked: main.openAddDevice() }
        }
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Rectangle {
                visible: main.devices.length > 0
                width: parent.width
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid
                clip: true

                height: Math.min(main.devices.length * 64, parent.height)
                onHeightChanged: devicesList.forceLayout()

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
                            anchors.leftMargin: theme.spaceXl
                            anchors.rightMargin: theme.spaceM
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
                                RowLayout {
                                    spacing: theme.spaceM
                                    Label {
                                        text: modelData.name
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                        Layout.maximumWidth: 240
                                    }
                                    Rectangle {
                                        visible: modelData.this
                                        Layout.alignment: Qt.AlignVCenter
                                        width: thisDeviceLabel.implicitWidth + 12
                                        height: 18
                                        radius: theme.radiusM
                                        color: Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.16)
                                        Label {
                                            id: thisDeviceLabel
                                            anchors.centerIn: parent
                                            text: qsTr("This computer")
                                            color: theme.highlight
                                            font.pixelSize: theme.fontTiny
                                            font.weight: Font.DemiBold
                                        }
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    visible: text.length > 0
                                    text: modelData.this ? "" : (modelData.kind === "mobile" ? qsTr("Phone") : qsTr("Computer"))
                                        + (modelData.addresses && modelData.addresses.length > 0
                                            ? " · " + qsTr("online now")
                                            : (modelData.seen ? " · " + qsTr("last seen %1").arg(main.timeAgo(modelData.seen)) : ""))
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontCaption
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
                            anchors.leftMargin: 54
                            anchors.rightMargin: theme.spaceXl
                            height: 1
                            color: theme.mid
                            visible: index < main.devices.length - 1
                        }
                    }
                }
            }

            EmptyState {
                visible: main.devices.length === 0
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
