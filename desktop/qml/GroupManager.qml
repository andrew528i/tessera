import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: manager
    property bool busy: false
    property bool creatingNew: false
    property string editingPath: ""
    property int groupCount: 0
    property int currentIndex: -1
    property string newGroupError: ""
    property string renamedTo: ""
    readonly property color dangerColor: theme.danger
    spacing: theme.spaceM

    signal closeRequested()
    signal createRequested(string path)
    signal renameRequested(string oldPath, string newPath)
    signal deleteRequested(string path, int count)

    onCreateRequested: path => renamedTo = path
    onRenameRequested: (oldPath, newPath) => renamedTo = newPath

    function setGroups(groups) {
        creatingNew = false
        editingPath = ""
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
        newGroupName.text = ""
        creatingNew = true
        Qt.callLater(function() { newGroupName.forceActiveFocus() })
    }

    function busyEditing() {
        return creatingNew || editingPath !== ""
    }

    function cancelEditing() {
        creatingNew = false
        editingPath = ""
        manager.forceActiveFocus()
    }

    function activate() {
        if (!busyEditing()) {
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
            editingPath = path
        }
    }

    function deleteCurrent() {
        const path = currentPath()
        if (path && currentIndex >= 0 && currentIndex < groupModel.count) {
            creatingNew = false
            editingPath = ""
            deleteRequested(path, groupModel.get(currentIndex).count)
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

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceM
        OverlayButton {
            objectName: "groupManagerBack"
            iconName: "back"
            Layout.preferredWidth: 40
            onClicked: manager.closeRequested()
            hint: qsTr("Back")
        }
        Label {
            text: qsTr("Groups")
            color: theme.windowText
            font.pixelSize: theme.fontLarge
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "newGroupButton"
            text: qsTr("New group")
            enabled: !manager.busy
            onClicked: manager.startNew()
        }
    }

    RowLayout {
        visible: manager.creatingNew
        Layout.fillWidth: true
        TesseraTextField {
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
        font.pixelSize: theme.fontTiny
    }

    Rectangle {
        id: groupCard
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(320, groupModel.count * 52 + (manager.editingPath ? 40 : 0))
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: theme.mid

    ListView {
        id: groupList
        objectName: "groupManagerList"
        anchors.fill: parent
        model: ListModel { id: groupModel }
        currentIndex: manager.currentIndex
        clip: true
        ScrollBar.vertical: TesseraScrollBar { parent: groupCard; x: parent.width + theme.spaceXs; height: parent.height }
        spacing: 0
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds

        delegate: Rectangle {
            required property int index
            required property string path
            required property int count
            readonly property bool editing: manager.editingPath === path
            onEditingChanged: {
                if (editing) {
                    Qt.callLater(function() {
                        renameField.forceActiveFocus()
                        renameField.selectAll()
                    })
                }
            }
            width: groupList.width
            height: editing ? 90 : 52
            color: manager.currentIndex === index ? Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.14) : "transparent"

            ColumnLayout {
                anchors.fill: parent
                anchors.leftMargin: theme.spaceXl
                anchors.rightMargin: theme.spaceS
                anchors.topMargin: theme.rowPaddingV
                anchors.bottomMargin: theme.rowPaddingV
                spacing: theme.spaceM

                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceS
                    Label {
                        Layout.fillWidth: true
                        text: editing && renameField.shownError ? renameField.shownError : path
                        elide: Text.ElideRight
                        color: editing && renameField.shownError ? manager.dangerColor : theme.windowText
                        font.pixelSize: theme.fontSmall
                        font.weight: Font.DemiBold
                    }
                    Label {
                        visible: !(editing && renameField.shownError)
                        text: count + (count === 1 ? qsTr(" entry") : qsTr(" entries"))
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                        Layout.rightMargin: theme.spaceS
                    }
                    OverlayButton {
                        objectName: "groupRenameButton"
                        compact: true
                        variant: "quiet"
                        visible: !editing
                        text: qsTr("Rename")
                        enabled: !manager.busy
                        onClicked: manager.editingPath = path
                    }
                    OverlayButton {
                        objectName: "groupDeleteButton"
                        compact: true
                        variant: "dangerQuiet"
                        visible: !editing
                        text: qsTr("Delete")
                        enabled: !manager.busy
                        onClicked: manager.deleteRequested(path, count)
                    }
                }

                RowLayout {
                    visible: editing
                    Layout.fillWidth: true
                    TesseraTextField {
                        id: renameField
                        objectName: "groupRenameField"
                        label: qsTr("Group name")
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
                anchors.leftMargin: theme.spaceXl
                anchors.rightMargin: theme.spaceXl
                height: 1
                color: theme.mid
                visible: index < groupModel.count - 1
            }
        }
    }
    }

    Label {
        visible: manager.groupCount === 0
        text: qsTr("No groups")
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
    }
}
