import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    readonly property string loadError: main.screenErrors["health"] || ""
    readonly property bool loading: loadError.length === 0 && (main.healthLoading || main.screenLoaded["health"] !== true)
    readonly property bool empty: !loading && loadError.length === 0 && main.health.reused.length === 0 && main.health.weak.length === 0
    readonly property bool hasFindings: !loading && loadError.length === 0 && (main.health.reused.length > 0 || main.health.weak.length > 0)
    TesseraPalette { id: theme }

    function entryFor(id, fallbackTitle) {
        const found = main.itemById(id)
        return {
            "title": found.title || fallbackTitle || "",
            "username": found.username || "",
            "icon": found.icon || "",
            "group": found.group || "",
            "path": id
        }
    }

    Keys.onEscapePressed: main.backToSettings()

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.spaceL
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            OverlayButton {
                objectName: "healthBack"
                variant: "quiet"
                iconName: "back"
                Layout.preferredWidth: theme.controlHeight
                Accessible.name: qsTr("Back")
                hint: qsTr("Back")
                onClicked: main.backToSettings()
            }
            Label { Layout.fillWidth: true; text: qsTr("Password check"); color: theme.windowText; font.pixelSize: theme.fontTitle; font.weight: Font.DemiBold }
        }

        Item {
            objectName: "healthLoading"
            visible: page.loading
            Layout.fillWidth: true
            Layout.fillHeight: true
            Column {
                anchors.centerIn: parent
                spacing: theme.spaceM
                TesseraBusyIndicator { anchors.horizontalCenter: parent.horizontalCenter; running: page.loading }
                Label { anchors.horizontalCenter: parent.horizontalCenter; text: qsTr("Loading…"); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
            }
        }

        EmptyState {
            objectName: "healthError"
            visible: page.loadError.length > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            iconName: "alert"
            iconColor: theme.warning
            title: qsTr("Could not load")
            text: page.loadError
            actionText: qsTr("Try again")
            actionObjectName: "healthRetry"
            onActionTriggered: page.main.openSection("health")
        }

        EmptyState {
            objectName: "healthEmpty"
            visible: page.empty
            Layout.fillWidth: true
            Layout.fillHeight: true
            iconName: "check"
            iconColor: theme.synced
            title: qsTr("All your passwords look good")
        }

        Flickable {
            visible: page.hasFindings
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: healthColumn.implicitHeight
            clip: true
            ScrollBar.vertical: TesseraScrollBar {}
            ColumnLayout {
                id: healthColumn
                width: parent.width
                spacing: theme.spaceL

                ColumnLayout {
                    visible: main.health.reused.length > 0
                    Layout.fillWidth: true
                    spacing: theme.spaceXs
                    Label { text: qsTr("Reused passwords"); color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("These entries share a password. If one site leaks it, the others are open too. Give each its own."); color: theme.placeholderText; font.pixelSize: theme.fontCaption }
                }
                Repeater {
                    model: main.health.reused
                    Rectangle {
                        id: reusedGroup
                        required property var modelData
                        visible: modelData.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: groupColumn.implicitHeight
                        radius: theme.radiusM
                        color: theme.base
                        border.width: 1
                        border.color: theme.mid
                        clip: true
                        ColumnLayout {
                            id: groupColumn
                            width: parent.width
                            spacing: 0
                            Repeater {
                                model: modelData
                                delegate: Rectangle {
                                    id: reusedRow
                                    required property var modelData
                                    required property int index
                                    readonly property var shown: page.entryFor(modelData.id, modelData.title)
                                    objectName: "healthReused:" + modelData.id
                                    function clicked() { page.main.openEntryById(modelData.id) }
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 54
                                    color: rowMouse.pressed ? theme.mid : rowMouse.containsMouse ? theme.midlight : "transparent"
                                    Accessible.role: Accessible.Button
                                    Accessible.name: shown.title + (shown.username ? ", " + shown.username : "")
                                    Accessible.onPressAction: reusedRow.clicked()
                                    activeFocusOnTab: true
                                    border.width: activeFocus ? 2 : 0
                                    border.color: theme.highlight
                                    Keys.onReturnPressed: reusedRow.clicked()
                                    Keys.onEnterPressed: reusedRow.clicked()
                                    Keys.onSpacePressed: reusedRow.clicked()
                                    EntryIcon {
                                        id: reusedIcon
                                        anchors.left: parent.left
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.verticalCenter: parent.verticalCenter
                                        title: reusedRow.shown.title
                                        source: reusedRow.shown.icon
                                        size: 32
                                    }
                                    Column {
                                        anchors.left: reusedIcon.right
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.right: parent.right
                                        anchors.rightMargin: theme.spaceXl
                                        anchors.verticalCenter: parent.verticalCenter
                                        spacing: theme.spaceXxs
                                        Label { width: parent.width; text: reusedRow.shown.title; color: theme.windowText; font.pixelSize: theme.fontBody; elide: Text.ElideRight }
                                        Label { width: parent.width; visible: text.length > 0; text: reusedRow.shown.username; color: theme.placeholderText; font.pixelSize: theme.fontCaption; elide: Text.ElideRight }
                                    }
                                    Rectangle {
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.bottom: parent.bottom
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.rightMargin: theme.spaceXl
                                        height: 1
                                        color: theme.mid
                                        visible: reusedRow.index < reusedGroup.modelData.length - 1
                                    }
                                    MouseArea {
                                        id: rowMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onClicked: reusedRow.clicked()
                                    }
                                }
                            }
                        }
                    }
                }

                ColumnLayout {
                    visible: main.health.weak.length > 0
                    Layout.fillWidth: true
                    Layout.topMargin: theme.spaceS
                    spacing: theme.spaceXs
                    Label { text: qsTr("Weak passwords"); color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("These are easy to guess. Replace them with generated ones."); color: theme.placeholderText; font.pixelSize: theme.fontCaption }
                }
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
                            delegate: Rectangle {
                                id: weakRow
                                required property var modelData
                                required property int index
                                readonly property var shown: page.entryFor(modelData.id, modelData.title)
                                objectName: "healthEntry:" + modelData.id
                                function clicked() { page.main.openEntryById(modelData.id) }
                                Layout.fillWidth: true
                                Layout.preferredHeight: 54
                                color: weakMouse.pressed ? theme.mid : weakMouse.containsMouse ? theme.midlight : "transparent"
                                Accessible.role: Accessible.Button
                                Accessible.name: shown.title + (shown.username ? ", " + shown.username : "")
                                Accessible.onPressAction: weakRow.clicked()
                                activeFocusOnTab: true
                                border.width: activeFocus ? 2 : 0
                                border.color: theme.highlight
                                Keys.onReturnPressed: weakRow.clicked()
                                Keys.onEnterPressed: weakRow.clicked()
                                Keys.onSpacePressed: weakRow.clicked()
                                EntryIcon {
                                    id: weakIcon
                                    anchors.left: parent.left
                                    anchors.leftMargin: theme.spaceXl
                                    anchors.verticalCenter: parent.verticalCenter
                                    title: weakRow.shown.title
                                    source: weakRow.shown.icon
                                    size: 32
                                }
                                Column {
                                    anchors.left: weakIcon.right
                                    anchors.leftMargin: theme.spaceXl
                                    anchors.right: parent.right
                                    anchors.rightMargin: theme.spaceXl
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: theme.spaceXxs
                                    Label { width: parent.width; text: weakRow.shown.title; color: theme.windowText; font.pixelSize: theme.fontBody; elide: Text.ElideRight }
                                    Label { width: parent.width; visible: text.length > 0; text: weakRow.shown.username; color: theme.placeholderText; font.pixelSize: theme.fontCaption; elide: Text.ElideRight }
                                }
                                Rectangle {
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.bottom: parent.bottom
                                    anchors.leftMargin: theme.spaceXl
                                    anchors.rightMargin: theme.spaceXl
                                    height: 1
                                    color: theme.mid
                                    visible: weakRow.index < main.health.weak.length - 1
                                }
                                MouseArea {
                                    id: weakMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    onClicked: weakRow.clicked()
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
