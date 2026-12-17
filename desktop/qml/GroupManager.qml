import QtQuick
import QtQuick.Controls.Basic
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
    property string renamedTo: ""
    readonly property color dangerColor: palette.danger
    spacing: 8

    signal closeRequested()
    signal createRequested(string path)
    signal renameRequested(string oldPath, string newPath)
    signal deleteRequested(string path)

    onCreateRequested: path => renamedTo = path
    onRenameRequested: (oldPath, newPath) => renamedTo = newPath

    function setGroups(groups) {
        creatingNew = false
        editingPath = ""
        deletePath = ""
        groupModel.clear()
        for (const group of groups) {
            groupModel.append(group)
        }
        groupCount = groups.length
        const followed = renamedTo ? groups.findIndex(group => group.path === renamedTo) : -1
        if (followed >= 0) {
            renamedTo = ""
        }
        currentIndex = followed >= 0 ? followed : groupCount > 0 ? Math.min(Math.max(currentIndex, 0), groupCount - 1) : -1
    }

    function startNew() {
        editingPath = ""
        deletePath = ""
        newGroupName.text = ""
        creatingNew = true
        Qt.callLater(function() { newGroupName.forceActiveFocus() })
    }

    function busyEditing() {
        return creatingNew || editingPath !== "" || deletePath !== ""
    }

    function cancelEditing() {
        creatingNew = false
        editingPath = ""
        deletePath = ""
        manager.forceActiveFocus()
    }

    function activate() {
        if (deletePath) {
            deleteRequested(deletePath)
        } else if (!busyEditing()) {
            renameCurrent()
        }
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
            creatingNew = false
            deletePath = ""
            editingPath = path
        }
    }

    function deleteCurrent() {
        const path = currentPath()
        if (path && deletePath === path) {
            deleteRequested(path)
        } else if (path) {
            creatingNew = false
            editingPath = ""
            deletePath = path
        }
    }

    function pathError(oldPath, newPath) {
        if (!newPath) {
            return qsTr("Group name is required")
        }
        if (newPath.includes("/")) {
            return qsTr("Group names cannot contain /")
        }
        if (oldPath && oldPath === newPath) {
            return qsTr("The group already has this name")
        }
        for (let index = 0; index < groupModel.count; ++index) {
            if (groupModel.get(index).path === newPath) {
                return qsTr("This group already exists")
            }
        }
        return ""
    }

    TesseraPalette { id: palette }

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: qsTr("Groups")
            color: palette.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "newGroupButton"
            text: qsTr("New group")
            enabled: !manager.busy
            onClicked: manager.startNew()
        }
        OverlayButton {
            objectName: "groupManagerBack"
            text: "←"
            Layout.preferredWidth: 40
            onClicked: manager.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
        }
    }

    RowLayout {
        visible: manager.creatingNew
        Layout.fillWidth: true
        TextField {
            id: newGroupName
            objectName: "newGroupName"
            Layout.fillWidth: true
            placeholderText: qsTr("Group name")
            enabled: !manager.busy
            onTextChanged: manager.newGroupError = manager.pathError("", text.trim())
            onAccepted: {
                if (!manager.newGroupError) {
                    manager.createRequested(text.trim())
                }
            }
            Keys.onEscapePressed: manager.cancelEditing()
        }
        OverlayButton {
            objectName: "saveNewGroupButton"
            text: qsTr("Add")
            enabled: !manager.busy && !manager.newGroupError && newGroupName.text.trim()
            onClicked: manager.createRequested(newGroupName.text.trim())
        }
        OverlayButton {
            text: qsTr("Cancel")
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

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(320, groupModel.count * 52 + (manager.editingPath || manager.deletePath ? 40 : 0))
        radius: 8
        color: palette.base
        border.width: 1
        border.color: palette.mid
        clip: true

    ListView {
        id: groupList
        objectName: "groupManagerList"
        anchors.fill: parent
        model: ListModel { id: groupModel }
        currentIndex: manager.currentIndex
        clip: true
        spacing: 0
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds

        delegate: Rectangle {
            required property int index
            required property string path
            required property int count
            readonly property bool editing: manager.editingPath === path
            readonly property bool deleting: manager.deletePath === path
            onEditingChanged: {
                if (editing) {
                    Qt.callLater(function() {
                        renameField.forceActiveFocus()
                        renameField.selectAll()
                    })
                }
            }
            width: groupList.width
            height: editing || deleting ? 90 : 52
            color: manager.currentIndex === index ? Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.14) : "transparent"

            ColumnLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 6
                anchors.topMargin: 9
                anchors.bottomMargin: 9
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Label {
                        Layout.fillWidth: true
                        text: editing && renameField.shownError ? renameField.shownError : path
                        elide: Text.ElideRight
                        color: editing && renameField.shownError ? manager.dangerColor : palette.windowText
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                    }
                    Label {
                        visible: !(editing && renameField.shownError)
                        text: count + (count === 1 ? qsTr(" entry") : qsTr(" entries"))
                        color: palette.placeholderText
                        font.pixelSize: 11
                        Layout.rightMargin: 6
                    }
                    OverlayButton {
                        objectName: "groupRenameButton"
                        variant: "quiet"
                        visible: !editing && !deleting
                        text: qsTr("Rename")
                        enabled: !manager.busy
                        onClicked: manager.editingPath = path
                    }
                    OverlayButton {
                        objectName: "groupDeleteButton"
                        variant: "danger"
                        visible: !editing && !deleting
                        text: qsTr("Delete")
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
                        readonly property string shownError: text.trim() === path ? "" : renameError
                        Layout.fillWidth: true
                        Layout.preferredHeight: 32
                        text: path
                        enabled: !manager.busy
                        onAccepted: {
                            if (!renameError) {
                                manager.renameRequested(path, text.trim())
                            }
                        }
                        Keys.onEscapePressed: manager.cancelEditing()
                    }
                    OverlayButton {
                        objectName: "saveGroupRenameButton"
                        text: qsTr("Save")
                        enabled: !manager.busy && !renameField.renameError && renameField.text.trim()
                        onClicked: manager.renameRequested(path, renameField.text.trim())
                    }
                    OverlayButton {
                        text: qsTr("Cancel")
                        enabled: !manager.busy
                        onClicked: manager.editingPath = ""
                    }
                }

                RowLayout {
                    visible: deleting
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Delete this group? Its entries move to General.")
                        elide: Text.ElideRight
                        color: palette.windowText
                        font.pixelSize: 11
                    }
                    OverlayButton {
                        text: qsTr("Cancel")
                        enabled: !manager.busy
                        onClicked: manager.deletePath = ""
                    }
                    OverlayButton {
                        objectName: "confirmDeleteGroupButton"
                        variant: "danger"
                        text: qsTr("Delete group")
                        enabled: !manager.busy
                        onClicked: manager.deleteRequested(path)
                    }
                }
            }

            MouseArea {
                anchors.left: parent.left
                anchors.top: parent.top
                width: Math.max(80, parent.width - 210)
                height: 50
                onClicked: manager.currentIndex = index
            }

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                height: 1
                color: palette.mid
                visible: index < groupModel.count - 1
            }
        }
    }
    }

    Label {
        visible: manager.groupCount === 0
        text: qsTr("No groups")
        color: palette.placeholderText
        font.pixelSize: 11
    }
}
