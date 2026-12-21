import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    required property var main
    color: Qt.rgba(0, 0, 0, 0.55)

    TesseraPalette { id: theme }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(560, parent.width - 40)
        height: Math.min(600, parent.height - 40)
        radius: 12
        color: theme.window
        border.width: 1
        border.color: theme.mid
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 8
            Label { text: qsTr("Choose entries for %1").arg(main.chooseGroup); color: theme.windowText; font.pixelSize: 16; font.weight: Font.DemiBold }
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                radius: 7
                color: theme.base
                TextInput {
                    id: chooseSearch
                    objectName: "chooseSearch"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    color: theme.windowText
                    selectionColor: theme.highlight
                    selectedTextColor: theme.highlightedText
                    font.pixelSize: 13
                    clip: true
                    onTextChanged: chooseList.model = main.chooseRows(text)
                }
                Label { anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter; visible: chooseSearch.text.length === 0; text: qsTr("Search"); color: theme.faint; font.pixelSize: 13 }
            }
            ListView {
                id: chooseList
                objectName: "chooseList"
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 2
                model: main.chooseRows("")
                delegate: Rectangle {
                    required property var modelData
                    objectName: "chooseRow:" + modelData.title
                    width: chooseList.width
                    height: 40
                    radius: 6
                    color: rowMouse.containsMouse ? theme.midlight : (main.chooseTicked[modelData.path] ? theme.selection : "transparent")
                    Label { anchors.left: parent.left; anchors.leftMargin: 10; anchors.verticalCenter: parent.verticalCenter; text: main.chooseTicked[modelData.path] ? "☑" : "☐"; color: theme.windowText; font.pixelSize: 14 }
                    Label { anchors.left: parent.left; anchors.leftMargin: 34; anchors.verticalCenter: parent.verticalCenter; text: modelData.title; color: theme.windowText; font.pixelSize: 13 }
                    Label { anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter; text: modelData.group ? modelData.group : (modelData.heading || ""); color: theme.placeholderText; font.pixelSize: 11; visible: !modelData.heading }
                    Label { visible: !!modelData.heading; anchors.left: parent.left; anchors.leftMargin: 10; anchors.verticalCenter: parent.verticalCenter; text: modelData.heading || ""; color: theme.placeholderText; font.pixelSize: 11; font.weight: Font.DemiBold }
                    MouseArea {
                        id: rowMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: if (!modelData.heading) main.chooseToggled(modelData.path)
                    }
                }
            }
            RowLayout {
                spacing: 8
                Label { objectName: "chooseDelta"; Layout.fillWidth: true; text: main.chooseText(); color: theme.placeholderText; font.pixelSize: 12 }
                OverlayButton { objectName: "chooseCancel"; text: qsTr("Cancel"); onClicked: main.chooseEntriesOpen = false }
                OverlayButton { objectName: "chooseSave"; variant: "primary"; text: main.chooseSaveLabel(); enabled: main.chooseDelta().added + main.chooseDelta().removed > 0; onClicked: main.saveChoose() }
            }
        }
    }
    Keys.onPressed: function(event) {
        if (event.key === Qt.Key_Escape) {
            main.chooseEntriesOpen = false
            event.accepted = true
        }
    }
    focus: true
}
