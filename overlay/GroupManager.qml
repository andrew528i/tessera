import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: manager
    property bool busy: false
    property bool creatingNew: false
    property string editingPath: ""
    property string deletePath: ""
    property int groupCount: 0
    property int currentIndex: -1
    property string newGroupError: ""
    readonly property color dangerColor: "#c94f5d"
    spacing: 8

    signal closeRequested()
    signal createRequested(string path)
    signal renameRequested(string oldPath, string newPath)
    signal deleteRequested(string path)

    function setGroups(groups) {
        creatingNew = false
        editingPath = ""
        deletePath = ""
        groupModel.clear()
        for (const group of groups) {
            groupModel.append(group)
        }
        groupCount = groups.length
        currentIndex = groupCount > 0 ? 0 : -1
    }

    function currentPath() {
        return currentIndex >= 0 && currentIndex < groupModel.count ? groupModel.get(currentIndex).path : ""
    }

    function moveSelection(offset) {
        if (groupModel.count > 0) {
            currentIndex = Math.max(0, Math.min(groupModel.count - 1, currentIndex + offset))
        }
    }

    function renameCurrent() {
        const path = currentPath()
        if (path) {
            editingPath = path
        }
    }

    function deleteCurrent() {
        const path = currentPath()
        if (path) {
            deletePath = path
        }
    }

    function pathError(oldPath, newPath) {
        if (!newPath) {
            return "Group name is required"
        }
        if (newPath.includes("/")) {
            return "Group names cannot contain /"
        }
        if (oldPath && oldPath === newPath) {
            return "The group already has this name"
        }
        for (let index = 0; index < groupModel.count; ++index) {
            if (groupModel.get(index).path === newPath) {
                return "This group already exists"
            }
        }
        return ""
    }

    TesseraPalette { id: palette }

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: "Groups"
            color: palette.windowText
            font.pixelSize: 14
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "newGroupButton"
            text: "New group"
            enabled: !manager.busy
            onClicked: {
                newGroupName.text = ""
                manager.creatingNew = true
                Qt.callLater(function() { newGroupName.forceActiveFocus() })
            }
        }
        OverlayButton {
            objectName: "groupManagerBack"
            text: "←"
            Layout.preferredWidth: 40
            onClicked: manager.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: "Back"
        }
    }

    RowLayout {
        visible: manager.creatingNew
        Layout.fillWidth: true
        TextField {
            id: newGroupName
            objectName: "newGroupName"
            Layout.fillWidth: true
            placeholderText: "Parent/Nested group"
            enabled: !manager.busy
            onTextChanged: manager.newGroupError = manager.pathError("", text.trim())
            onAccepted: {
                if (!manager.newGroupError) {
                    manager.createRequested(text.trim())
                }
            }
            Keys.onEscapePressed: manager.creatingNew = false
        }
        OverlayButton {
            objectName: "saveNewGroupButton"
            text: "Add"
            enabled: !manager.busy && !manager.newGroupError && newGroupName.text.trim()
            onClicked: manager.createRequested(newGroupName.text.trim())
        }
        OverlayButton {
            text: "Cancel"
            enabled: !manager.busy
            onClicked: manager.creatingNew = false
        }
    }

    Label {
        visible: manager.creatingNew && manager.newGroupError
        text: manager.newGroupError
        color: manager.dangerColor
        font.pixelSize: 10
    }

    ListView {
        id: groupList
        objectName: "groupManagerList"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(280, groupModel.count * 52 + (manager.editingPath || manager.deletePath ? 40 : 0))
        model: ListModel { id: groupModel }
        currentIndex: manager.currentIndex
        clip: true
        spacing: 4
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds

        delegate: Rectangle {
            required property int index
            required property string path
            required property int count
            readonly property bool editing: manager.editingPath === path
            readonly property bool deleting: manager.deletePath === path
            width: groupList.width
            height: editing || deleting ? 86 : 48
            radius: 6
            color: palette.midlight
            border.width: manager.currentIndex === index ? 1 : 0
            border.color: palette.highlight

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 8
                spacing: 6

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: editing && renameField.renameError ? renameField.renameError : path + "  ·  " + count + (count === 1 ? " entry" : " entries")
                        elide: Text.ElideRight
                        color: editing && renameField.renameError ? manager.dangerColor : palette.windowText
                        font.pixelSize: 11
                    }
                    OverlayButton {
                        objectName: "groupRenameButton"
                        visible: !editing && !deleting
                        text: "Rename"
                        enabled: !manager.busy
                        onClicked: manager.editingPath = path
                    }
                    OverlayButton {
                        objectName: "groupDeleteButton"
                        variant: "danger"
                        visible: !editing && !deleting
                        text: "Delete"
                        enabled: !manager.busy
                        onClicked: manager.deletePath = path
                    }
                }

                RowLayout {
                    visible: editing
                    Layout.fillWidth: true
                    TextField {
                        id: renameField
                        objectName: "groupRenameField"
                        property string renameError: manager.pathError(path, text.trim())
                        Layout.fillWidth: true
                        text: path
                        enabled: !manager.busy
                        onTextChanged: renameError = manager.pathError(path, text.trim())
                        onAccepted: {
                            if (!renameError) {
                                manager.renameRequested(path, text.trim())
                            }
                        }
                        Keys.onEscapePressed: manager.editingPath = ""
                    }
                    OverlayButton {
                        objectName: "saveGroupRenameButton"
                        text: "Save"
                        enabled: !manager.busy && !renameField.renameError && renameField.text.trim()
                        onClicked: manager.renameRequested(path, renameField.text.trim())
                    }
                    OverlayButton {
                        text: "Cancel"
                        enabled: !manager.busy
                        onClicked: manager.editingPath = ""
                    }
                }

                RowLayout {
                    visible: deleting
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: "Delete this group? Its entries stay, without a group."
                        color: palette.windowText
                        font.pixelSize: 10
                    }
                    OverlayButton {
                        objectName: "confirmDeleteGroupButton"
                        variant: "danger"
                        text: "Delete all"
                        enabled: !manager.busy
                        onClicked: manager.deleteRequested(path)
                    }
                    OverlayButton {
                        text: "Cancel"
                        enabled: !manager.busy
                        onClicked: manager.deletePath = ""
                    }
                }
            }

            MouseArea {
                anchors.left: parent.left
                anchors.top: parent.top
                width: Math.max(80, parent.width - 210)
                height: 48
                onClicked: manager.currentIndex = index
            }
        }
    }

    Label {
        visible: manager.groupCount === 0
        text: "No groups"
        color: palette.placeholderText
        font.pixelSize: 11
    }
}
