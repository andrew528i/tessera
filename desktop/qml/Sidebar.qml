import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Groups.js" as Groups

Rectangle {
    id: sidebar
    required property var main
    readonly property bool tight: main.width < 900
    readonly property bool rail: tight || main.settings.sidebarNarrow === true
    readonly property bool attention: main.status.unlocked === true && (!!main.status.syncError || main.status.recovery === true || main.status.newerFormat === true)
    readonly property bool away: main.status.unlocked === true && !attention && main.offlineLine().length > 0
    readonly property int margin: theme.spaceS
    readonly property int rowWidth: 40
    readonly property int nameWidth: Math.ceil(Math.max(...main.sidebarSections.map(name => names.advanceWidth(main.sectionTitle(name)))))
    readonly property int narrowWidth: rowWidth + 2 * margin
    readonly property int fullWidth: Math.max(216, Math.min(280, rowWidth + nameWidth + theme.spaceL + 2 * margin))
    property real shownWidth: rail ? narrowWidth : fullWidth
    property bool switching: false
    color: theme.base
    border.width: 0
    clip: true

    Behavior on shownWidth {
        enabled: sidebar.switching && !theme.reducedMotion
        NumberAnimation {
            duration: theme.motionQuick
            easing.type: Easing.OutCubic
            onRunningChanged: if (!running) sidebar.switching = false
        }
    }

    function toggle() {
        switching = !theme.reducedMotion
        main.api.setSidebarNarrow(!rail)
    }

    function sectionIcon(name) {
        const icons = { "passwords": "key", "devices": "devices", "trash": "trash", "settings": "settings" }
        return icons[name] || ""
    }

    TesseraPalette { id: theme }
    FontMetrics { id: names; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: sidebar.margin
        spacing: sidebar.main.height < 560 ? theme.spaceXs : theme.spaceS

        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            OverlayButton {
                objectName: "sidebarToggle"
                visible: !sidebar.tight
                variant: "quiet"
                iconName: "sidebar"
                width: sidebar.rowWidth
                height: parent.height
                hint: sidebar.rail ? qsTr("Show the names") : qsTr("Show only the icons")
                hintBeside: sidebar.rail
                onClicked: sidebar.toggle()
            }
            Mark {
                objectName: "sidebarMark"
                visible: sidebar.tight || !sidebar.rail
                size: 14
                x: sidebar.tight ? (sidebar.rowWidth - width) / 2 : sidebar.rowWidth + theme.spaceXs
                anchors.verticalCenter: parent.verticalCenter
            }
            Label {
                visible: !sidebar.rail
                x: sidebar.rowWidth + theme.spaceXs + 14 + theme.spaceM
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("Tessera")
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
            }
        }

        SidebarRow { bar: sidebar; name: "passwords" }
        SidebarRow { bar: sidebar; name: "devices" }
        SidebarRow { bar: sidebar; name: "trash" }
        Item { Layout.fillHeight: true }
        SidebarRow { bar: sidebar; name: "settings" }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: theme.mid
        }

        Item {
            visible: !sidebar.rail && statusLabel.text.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: statusLabel.implicitHeight
            Label {
                id: statusLabel
                objectName: "statusLine"
                x: (sidebar.rowWidth - 16) / 2
                width: sidebar.fullWidth - 2 * sidebar.margin - 2 * x
                text: sidebar.main.statusLine()
                color: sidebar.main.status.syncError ? theme.danger : sidebar.main.status.newerFormat === true && sidebar.main.status.unlocked === true ? theme.warning : theme.placeholderText
                font.pixelSize: theme.fontCaption
                wrapMode: Text.WordWrap
            }
            MouseArea {
                anchors.fill: parent
                enabled: sidebar.main.status.newerFormat === true && sidebar.main.status.unlocked === true
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                Accessible.ignored: !enabled
                Accessible.role: Accessible.Link
                Accessible.name: statusLabel.text
                onClicked: sidebar.main.newerFormatOpen = true
            }
        }

        GridLayout {
            columnSpacing: 0
            rowSpacing: theme.spaceXs
            OverlayButton {
                objectName: "sidebarAttentionButton"
                Layout.row: 0
                Layout.column: 0
                visible: sidebar.rail && sidebar.attention
                variant: "dangerQuiet"
                iconName: "alert"
                Layout.preferredWidth: sidebar.rowWidth
                Layout.preferredHeight: 28
                hintBeside: true
                hint: sidebar.main.statusLine()
                onClicked: {
                    if (sidebar.main.status.newerFormat === true) {
                        sidebar.main.newerFormatOpen = true
                    } else if (sidebar.main.status.recovery === true) {
                        sidebar.main.openRecovery()
                    } else {
                        sidebar.main.selectSection("devices")
                    }
                }
            }
            OverlayButton {
                objectName: "sidebarSyncButton"
                Layout.row: sidebar.rail ? 1 : 2
                Layout.column: sidebar.rail ? 0 : 1
                variant: "quiet"
                iconName: "sync"
                Layout.preferredWidth: sidebar.rowWidth
                Layout.preferredHeight: 28
                enabled: !!sidebar.main.status.unlocked && !sidebar.main.status.syncing
                onClicked: sidebar.main.api.syncNow()
                readonly property string label: sidebar.main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")
                Accessible.role: Accessible.Button
                Accessible.name: label
                Accessible.description: sidebar.rail ? sidebar.main.statusLine() : Groups.shownKeys(shortcut)
                hintBeside: sidebar.rail
                hint: sidebar.rail && !sidebar.attention ? label + "\n" + sidebar.main.statusLine() : label
                shortcut: sidebar.main.shortcuts.sync
                Rectangle {
                    objectName: "sidebarAwayDot"
                    visible: sidebar.rail && sidebar.away
                    x: parent.width / 2 + 5
                    y: parent.height / 2 + 3
                    width: 7
                    height: 7
                    radius: 3.5
                    color: theme.placeholderText
                    border.width: 1
                    border.color: theme.base
                }
            }
            OverlayButton {
                objectName: "sidebarLockButton"
                Layout.row: 2
                Layout.column: 0
                variant: "quiet"
                iconName: "lock"
                Layout.preferredWidth: sidebar.rowWidth
                Layout.preferredHeight: 28
                onClicked: sidebar.main.api.lock()
                Accessible.role: Accessible.Button
                hintBeside: sidebar.rail
                hint: qsTr("Lock")
                shortcut: sidebar.main.shortcuts.lock
            }
        }
    }
}
