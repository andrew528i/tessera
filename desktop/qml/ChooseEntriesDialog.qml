import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    required property var main
    objectName: "chooseEntriesDialog"
    visible: main.chooseEntriesOpen
    preferredWidth: 560
    title: qsTr("Choose entries for %1").arg(main.chooseGroup)
    acceptText: main.chooseSaveLabel()
    acceptEnabled: main.chooseDelta().added + main.chooseDelta().removed > 0
    acceptHint: qsTr("Tick or untick entries to change what is in the group.")
    rejectText: qsTr("Cancel")
    acceptObjectName: "chooseSave"
    rejectObjectName: "chooseCancel"
    onAccepted: main.saveChoose()
    onClosed: main.chooseEntriesOpen = false

    TesseraPalette { id: theme }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 32
        radius: theme.radiusM
        color: theme.base
        TextInput {
            id: chooseSearch
            objectName: "chooseSearch"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: theme.spaceL
            anchors.rightMargin: theme.spaceL
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            font.pixelSize: theme.fontBody
            clip: true
            onTextChanged: chooseList.model = main.chooseRows(text)
        }
        Label { anchors.right: parent.right; anchors.rightMargin: theme.spaceL; anchors.verticalCenter: parent.verticalCenter; visible: chooseSearch.text.length === 0; text: qsTr("Search"); color: theme.faint; font.pixelSize: theme.fontBody }
    }
    ListView {
        id: chooseList
        objectName: "chooseList"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(420, Math.max(160, (dialog.parent ? dialog.parent.height : 600) - 260))
        clip: true
        ScrollBar.vertical: TesseraScrollBar {}
        spacing: theme.spaceXxs
        model: main.chooseRows("")
        delegate: Rectangle {
            required property var modelData
            objectName: "chooseRow:" + modelData.title
            width: chooseList.width
            height: 40
            radius: theme.radiusS
            color: rowMouse.containsMouse ? theme.midlight : (main.chooseTicked[modelData.path] ? theme.selection : "transparent")
            Label { anchors.left: parent.left; anchors.leftMargin: theme.spaceL; anchors.verticalCenter: parent.verticalCenter; text: main.chooseTicked[modelData.path] ? "☑" : "☐"; color: theme.windowText; font.pixelSize: theme.fontBody }
            Label { anchors.left: parent.left; anchors.leftMargin: 34; anchors.verticalCenter: parent.verticalCenter; text: modelData.title; color: theme.windowText; font.pixelSize: theme.fontBody }
            Label { anchors.right: parent.right; anchors.rightMargin: theme.spaceL; anchors.verticalCenter: parent.verticalCenter; text: modelData.group ? modelData.group : (modelData.heading || ""); color: theme.placeholderText; font.pixelSize: theme.fontCaption; visible: !modelData.heading }
            Label { visible: !!modelData.heading; anchors.left: parent.left; anchors.leftMargin: theme.spaceL; anchors.verticalCenter: parent.verticalCenter; text: modelData.heading || ""; color: theme.placeholderText; font.pixelSize: theme.fontCaption; font.weight: Font.DemiBold }
            MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                onClicked: if (!modelData.heading) main.chooseToggled(modelData.path)
            }
        }
    }
    Label { objectName: "chooseDelta"; Layout.fillWidth: true; visible: text.length > 0; text: main.chooseText(); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
}
