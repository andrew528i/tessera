import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    required property var main
    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.spaceL
        Label { text: qsTr("Password check"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        Label {
            visible: main.health.reused.length === 0 && main.health.weak.length === 0
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: 30
            text: qsTr("All your passwords look good")
            color: theme.placeholderText
            font.pixelSize: theme.fontBody
        }
        Flickable {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: healthColumn.implicitHeight
            clip: true
            ColumnLayout {
                id: healthColumn
                width: parent.width
                spacing: theme.spaceM
                Label { visible: main.health.reused.length > 0; text: qsTr("Reused passwords"); color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
                Rectangle {
                    visible: main.health.reused.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: reusedColumn.implicitHeight
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true
                    ColumnLayout {
                        id: reusedColumn
                        width: parent.width
                        spacing: 0
                        Repeater {
                            model: main.health.reused
                            delegate: ColumnLayout {
                                id: reusedRow
                                required property var modelData
                                required property int index
                                Layout.fillWidth: true
                                spacing: 0
                                Item {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 44
                                    Row {
                                        anchors.left: parent.left
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.verticalCenter: parent.verticalCenter
                                        spacing: theme.spaceM
                                        Repeater {
                                            model: reusedRow.modelData
                                            delegate: OverlayButton {
                                                required property var modelData
                                                objectName: "healthReused:" + modelData.id
                                                fontSize: 11
                                                variant: "quiet"
                                                text: modelData.title
                                                onClicked: main.openEntryById(modelData.id)
                                            }
                                        }
                                    }
                                }
                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: theme.spaceXl
                                    Layout.rightMargin: theme.spaceXl
                                    Layout.preferredHeight: 1
                                    color: theme.mid
                                    visible: reusedRow.index < main.health.reused.length - 1
                                }
                            }
                        }
                    }
                }
                Label { visible: main.health.weak.length > 0; text: qsTr("Weak passwords"); color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
                Rectangle {
                    visible: main.health.weak.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: weakColumn.implicitHeight
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true
                    ColumnLayout {
                        id: weakColumn
                        width: parent.width
                        spacing: 0
                        Repeater {
                            model: main.health.weak
                            delegate: ColumnLayout {
                                required property var modelData
                                required property int index
                                Layout.fillWidth: true
                                spacing: 0
                                Item {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 44
                                    Row {
                                        anchors.left: parent.left
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.verticalCenter: parent.verticalCenter
                                        spacing: theme.spaceM
                                        OverlayButton { objectName: "healthEntry:" + modelData.id; fontSize: 11; variant: "quiet"; text: modelData.title; onClicked: main.openEntryById(modelData.id) }
                                    }
                                }
                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: theme.spaceXl
                                    Layout.rightMargin: theme.spaceXl
                                    Layout.preferredHeight: 1
                                    color: theme.mid
                                    visible: index < main.health.weak.length - 1
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
