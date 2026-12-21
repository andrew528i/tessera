import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: sidebar
    required property var main
    color: theme.base
    border.width: 0

    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: main.width < 980 ? theme.spaceS : theme.spaceXl
        spacing: main.height < 560 ? theme.spaceXs : theme.spaceS

        RowLayout {
            Layout.leftMargin: theme.spaceM
            Layout.topMargin: theme.spaceXs
            Layout.bottomMargin: theme.spaceS
            spacing: theme.spaceM
            Mark {
                objectName: "sidebarMark"
                size: 14
                Layout.alignment: Qt.AlignVCenter
            }
            Label {
                text: qsTr("Tessera")
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
                Layout.alignment: Qt.AlignVCenter
            }
        }

        Repeater {
            model: main.sectionNames
            delegate: Rectangle {
                required property var modelData
                required property int index
                objectName: "section:" + modelData[0]
                Layout.fillWidth: true
                Layout.preferredHeight: main.height < 560 ? 28 : 34
                radius: theme.radiusM
                color: main.section === modelData[0] ? theme.selection : (sectionMouse.containsMouse ? theme.midlight : "transparent")
                Label {
                    anchors.left: parent.left
                    anchors.leftMargin: theme.spaceL
                    anchors.verticalCenter: parent.verticalCenter
                    text: modelData[1]
                    color: main.section === modelData[0] ? theme.windowText : theme.placeholderText
                    font.pixelSize: theme.fontBody
                    font.weight: main.section === modelData[0] ? Font.DemiBold : Font.Normal
                }
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData[1]
                MouseArea {
                    id: sectionMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: main.selectSection(modelData[0])
                }
            }
        }

        Item { Layout.fillHeight: true }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: theme.mid
        }

        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: statusLabel.implicitHeight
            Label {
                id: statusLabel
                objectName: "statusLine"
                width: parent.width
                text: main.statusLine()
                color: main.status.syncError ? theme.danger : main.status.newerFormat === true && main.status.unlocked === true ? theme.warning : theme.placeholderText
                font.pixelSize: theme.fontCaption
                wrapMode: Text.WordWrap
            }
            MouseArea {
                anchors.fill: parent
                enabled: main.status.newerFormat === true && main.status.unlocked === true
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                Accessible.role: Accessible.Link
                Accessible.name: statusLabel.text
                onClicked: main.newerFormatOpen = true
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceS
            OverlayButton {
                objectName: "sidebarLockButton"
                variant: "quiet"
                icon.source: Qt.resolvedUrl(main.status.unlocked ? "icons/lock.svg" : "icons/unlock.svg")
                Layout.preferredWidth: 32
                Layout.preferredHeight: 28
                onClicked: main.status.unlocked ? main.api.lock() : main.showUnlockPanel()
                Accessible.role: Accessible.Button
                Accessible.name: main.status.unlocked ? qsTr("Lock") : qsTr("Unlock…")
                ToolTip.visible: hovered
                ToolTip.text: main.status.unlocked ? qsTr("Lock") + " (Ctrl+L)" : qsTr("Unlock…")
            }
            OverlayButton {
                objectName: "sidebarSyncButton"
                variant: "quiet"
                icon.source: Qt.resolvedUrl("icons/sync.svg")
                Layout.preferredWidth: 32
                Layout.preferredHeight: 28
                enabled: !!main.status.unlocked && !main.status.syncing
                onClicked: main.api.syncNow()
                Accessible.role: Accessible.Button
                Accessible.name: main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")
                ToolTip.visible: hovered
                ToolTip.text: (main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")) + " (F5)"
            }
            Item { Layout.fillWidth: true }
        }
    }
}
