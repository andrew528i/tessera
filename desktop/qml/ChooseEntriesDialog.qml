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
    onVisibleChanged: if (visible) { chooseSearch.text = ""; chooseList.model = main.chooseRows("") }

    TesseraPalette { id: theme }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: theme.fieldHeight
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: chooseSearch.activeFocus ? theme.highlight : theme.mid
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
            Accessible.role: Accessible.EditableText
            Accessible.name: qsTr("Search")
            onTextChanged: {
                chooseList.currentIndex = -1
                chooseList.model = main.chooseRows(text)
            }
            Keys.onTabPressed: event => {
                chooseList.forceActiveFocus()
                event.accepted = true
            }
            Keys.onBacktabPressed: event => {
                chooseList.forceActiveFocus()
                event.accepted = true
            }
        }
        Label { anchors.right: parent.right; anchors.rightMargin: theme.spaceL; anchors.verticalCenter: parent.verticalCenter; visible: chooseSearch.text.length === 0; text: qsTr("Search"); color: theme.placeholderText; font.pixelSize: theme.fontBody }
    }
    ListView {
        id: chooseList
        objectName: "chooseList"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(420, Math.max(120, main.height - 280))
        clip: true
        ScrollBar.vertical: TesseraScrollBar {}
        spacing: theme.spaceXxs
        activeFocusOnTab: true
        keyNavigationEnabled: false
        currentIndex: -1
        Accessible.role: Accessible.List
        Accessible.name: qsTr("Entries")
        model: main.chooseRows("")

        function rowAt(index) {
            return main.chooseRows(chooseSearch.text)[index] || null
        }

        function selectable(index) {
            const row = chooseList.rowAt(index)
            return row !== null && !row.heading
        }

        function move(delta) {
            let index = chooseList.currentIndex
            if (index < 0) {
                index = delta > 0 ? -1 : chooseList.count
            }
            for (index += delta; index >= 0 && index < chooseList.count; index += delta) {
                if (chooseList.selectable(index)) {
                    chooseList.currentIndex = index
                    chooseList.positionViewAtIndex(index, ListView.Contain)
                    return
                }
            }
        }

        onActiveFocusChanged: if (activeFocus && !selectable(currentIndex)) {
            move(1)
        }
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_Down) {
                chooseList.move(1)
                event.accepted = true
            } else if (event.key === Qt.Key_Up) {
                chooseList.move(-1)
                event.accepted = true
            } else if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                const row = chooseList.rowAt(chooseList.currentIndex)
                if (row && !row.heading) {
                    main.chooseToggled(row.path)
                }
                event.accepted = true
            }
        }
        delegate: Rectangle {
            id: chooseRow
            required property var modelData
            required property int index
            readonly property bool heading: !!modelData.heading
            readonly property bool ticked: main.chooseTicked[modelData.path] === true
            objectName: "chooseRow:" + modelData.title
            width: chooseList.width
            height: heading ? 28 : 44
            radius: theme.radiusS
            color: !heading && rowMouse.containsMouse ? theme.midlight : (ticked ? theme.selection : "transparent")
            border.width: !heading && theme.keyboard && chooseList.activeFocus && chooseList.currentIndex === index ? 1 : 0
            border.color: theme.highlight
            Accessible.role: heading ? Accessible.StaticText : Accessible.CheckBox
            Accessible.name: heading ? modelData.heading : modelData.title
            Accessible.checkable: !heading
            Accessible.checked: ticked
            Accessible.onPressAction: if (!heading) main.chooseToggled(modelData.path)

            Label {
                visible: chooseRow.heading
                anchors.left: parent.left
                anchors.leftMargin: theme.spaceL
                anchors.verticalCenter: parent.verticalCenter
                text: chooseRow.heading ? modelData.heading : ""
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
                font.weight: Font.DemiBold
            }
            Rectangle {
                id: chooseCheck
                visible: !chooseRow.heading
                anchors.left: parent.left
                anchors.leftMargin: theme.spaceS
                anchors.verticalCenter: parent.verticalCenter
                width: 20
                height: 20
                radius: width / 2
                color: chooseRow.ticked ? theme.highlight : "transparent"
                border.width: chooseRow.ticked ? 0 : 1.5
                border.color: theme.placeholderText
                Icon {
                    anchors.centerIn: parent
                    visible: chooseRow.ticked
                    name: "check"
                    color: theme.highlightedText
                    size: 12
                }
            }
            EntryIcon {
                id: chooseIcon
                visible: !chooseRow.heading
                anchors.left: chooseCheck.right
                anchors.leftMargin: theme.spaceS
                anchors.verticalCenter: parent.verticalCenter
                title: modelData.title
                source: modelData.icon || ""
                size: 26
            }
            Column {
                visible: !chooseRow.heading
                anchors.left: chooseIcon.right
                anchors.leftMargin: theme.spaceL
                anchors.right: chooseGroupLabel.left
                anchors.rightMargin: theme.spaceS
                anchors.verticalCenter: parent.verticalCenter
                spacing: theme.spaceXxs
                Label { width: parent.width; text: modelData.title; color: theme.windowText; font.pixelSize: theme.fontBody; elide: Text.ElideRight }
                Label { width: parent.width; visible: text.length > 0; text: modelData.username || ""; color: theme.placeholderText; font.pixelSize: theme.fontCaption; elide: Text.ElideRight }
            }
            Label {
                id: chooseGroupLabel
                visible: !chooseRow.heading && text.length > 0
                anchors.right: parent.right
                anchors.rightMargin: theme.spaceL
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, chooseList.width * 0.3)
                text: modelData.group || ""
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignRight
            }
            MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: !chooseRow.heading
                onClicked: main.chooseToggled(modelData.path)
            }
        }
    }
    Label { objectName: "chooseDelta"; Layout.fillWidth: true; visible: text.length > 0; text: main.chooseText(); color: theme.placeholderText; font.pixelSize: theme.fontSmall }
}
