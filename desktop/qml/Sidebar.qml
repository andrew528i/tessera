import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: sidebar
    required property var main
    readonly property bool rail: main.width < 900
    readonly property bool attention: main.status.unlocked === true && (!!main.status.syncError || main.status.recovery === true || main.status.newerFormat === true)
    readonly property int fullWidth: Math.max(228, Math.min(280, Math.ceil(main.sectionNames.reduce((widest, section) => Math.max(widest, sectionMetrics.advanceWidth(section[1])), 0)) + 2 * theme.spaceXl + 3 * theme.spaceL + 18))
    color: theme.base
    border.width: 0

    function sectionIcon(name) {
        const icons = {
            "passwords": "key",
            "devices": "devices",
            "health": "shield",
            "activity": "clock",
            "importExport": "transfer",
            "trash": "trash",
            "settings": "settings"
        }
        return icons[name] || ""
    }

    TesseraPalette { id: theme }
    FontMetrics { id: sectionMetrics; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: sidebar.rail ? theme.spaceS : theme.spaceXl
        spacing: main.height < 560 ? theme.spaceXs : theme.spaceS

        RowLayout {
            Layout.leftMargin: sidebar.rail ? (sidebar.width - 2 * theme.spaceS - 14) / 2 : theme.spaceL
            Layout.topMargin: sidebar.rail ? theme.spaceL : theme.spaceXs
            Layout.preferredHeight: theme.controlHeight
            spacing: theme.spaceM
            Mark {
                objectName: "sidebarMark"
                size: 14
                Layout.alignment: Qt.AlignVCenter
            }
            Label {
                visible: !sidebar.rail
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
                id: sectionRow
                required property var modelData
                required property int index
                readonly property bool current: main.section === modelData[0]
                objectName: "section:" + modelData[0]
                Layout.fillWidth: true
                Layout.preferredHeight: main.height < 560 ? 28 : 34
                radius: theme.radiusM
                color: current ? theme.selection : sectionMouse.pressed ? theme.mid : sectionMouse.containsMouse ? theme.midlight : "transparent"
                border.width: activeFocus ? 2 : 0
                border.color: theme.highlight
                activeFocusOnTab: true
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData[1]
                Accessible.checkable: true
                Accessible.checked: current
                Accessible.selected: current
                Accessible.description: main.shortcuts.sections[index] || ""
                Accessible.onPressAction: main.selectSection(modelData[0])
                Keys.onReturnPressed: main.selectSection(modelData[0])
                Keys.onEnterPressed: main.selectSection(modelData[0])
                Keys.onSpacePressed: main.selectSection(modelData[0])

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: sidebar.rail ? (sectionRow.width - 16) / 2 : theme.spaceL
                    anchors.rightMargin: sidebar.rail ? 0 : theme.spaceL
                    spacing: theme.spaceL
                    Icon {
                        name: sidebar.sectionIcon(sectionRow.modelData[0])
                        color: sectionRow.current ? theme.windowText : theme.placeholderText
                        size: 16
                        Layout.alignment: Qt.AlignVCenter
                    }
                    Label {
                        objectName: "sectionLabel"
                        visible: !sidebar.rail
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        text: sectionRow.modelData[1]
                        color: sectionRow.current ? theme.windowText : theme.placeholderText
                        font.pixelSize: theme.fontBody
                        font.weight: sectionRow.current ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                }
                Hint {
                    objectName: "sectionHint"
                    beside: sidebar.rail
                    label: sectionRow.modelData[1]
                    keys: main.shortcuts.sections[sectionRow.index] || ""
                    wanted: (sectionMouse.containsMouse && !sectionMouse.pressed || sectionRow.activeFocus) && (sidebar.rail || keys.length > 0)
                }
                MouseArea {
                    id: sectionMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: {
                        main.selectSection(sectionRow.modelData[0])
                        const focused = sectionRow.Window.activeFocusItem
                        if (focused) {
                            focused.focus = false
                        }
                    }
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
            visible: !sidebar.rail
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceL
            Layout.rightMargin: theme.spaceL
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
                Accessible.ignored: !enabled
                Accessible.role: Accessible.Link
                Accessible.name: statusLabel.text
                onClicked: main.newerFormatOpen = true
            }
        }

        GridLayout {
            Layout.fillWidth: !sidebar.rail
            Layout.leftMargin: sidebar.rail ? 0 : theme.spaceXxs
            Layout.alignment: sidebar.rail ? Qt.AlignHCenter : Qt.AlignLeft
            columns: sidebar.rail ? 1 : 3
            columnSpacing: theme.spaceS
            rowSpacing: theme.spaceXs
            OverlayButton {
                objectName: "sidebarAttentionButton"
                visible: sidebar.rail && sidebar.attention
                variant: "dangerQuiet"
                iconName: "warning"
                Layout.preferredWidth: 32
                Layout.preferredHeight: 28
                onClicked: if (main.status.newerFormat === true) main.newerFormatOpen = true
                hintBeside: true
                hint: main.statusLine()
            }
            OverlayButton {
                objectName: "sidebarLockButton"
                variant: "quiet"
                iconName: "lock"
                Layout.preferredWidth: 32
                Layout.preferredHeight: 28
                onClicked: main.api.lock()
                Accessible.role: Accessible.Button
                hintBeside: sidebar.rail
                hint: qsTr("Lock")
                shortcut: main.shortcuts.lock
            }
            OverlayButton {
                objectName: "sidebarSyncButton"
                variant: "quiet"
                iconName: "sync"
                Layout.preferredWidth: 32
                Layout.preferredHeight: 28
                enabled: !!main.status.unlocked && !main.status.syncing
                onClicked: main.api.syncNow()
                Accessible.role: Accessible.Button
                hintBeside: sidebar.rail
                hint: main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")
                Accessible.description: sidebar.rail ? main.statusLine() : ""
                shortcut: main.shortcuts.sync
            }
            Item { visible: !sidebar.rail; Layout.fillWidth: true }
        }
    }
}
