import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Groups.js" as Groups
import "Keys.js" as Shown

Item {
    id: page
    required property var main
    function resetEditor() { entryPane.resetEditor() }
    function scrollToEntry(index) { entryList.positionViewAtIndex(index, ListView.Contain) }
    function typeToSearch(event) {
        const typed = event.text
        const modified = (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) !== 0
        if (!visible || main.editing || main.creatingEntry || modified || !/^[^\u0000-\u0020\u007f]/.test(typed)) {
            return
        }
        searchField.text = searchField.text + typed
        searchField.focusInput()
        event.accepted = true
    }
    Keys.onPressed: event => page.typeToSearch(event)
    function moveByKeyboard(step, extend) {
        entryList.pointerFocus = false
        main.moveSelection(step, extend)
    }
    function groupHint(current) {
        if (current.length === 0) {
            return qsTr("Choose a group first")
        }
        if (current === main.ungrouped) {
            return qsTr("General is not a group")
        }
        return qsTr("Choose a group first")
    }

    property int pairedBrowsers: -1
    function loadNextSteps() {
        main.refreshDevices()
        main.api.loadBrowsers()
    }
    function nextStep(id) {
        if (id === "phone") {
            main.selectSection("devices")
            main.openAddDevice()
        } else if (id === "browser") {
            main.openBrowsers()
        } else if (id === "import") {
            main.selectSection("importExport")
        } else if (id === "shortcut") {
            main.api.setShortcut(setupCard.shortcutText)
        } else if (id === "autostart") {
            main.api.setAutostart(true)
        }
    }
    Connections {
        target: page.main.api
        ignoreUnknownSignals: true
        function onScreenReady(screen, data) {
            if (screen === "browsers") {
                page.pairedBrowsers = (JSON.parse(data) || []).length
            }
        }
    }

    TesseraPalette { id: theme }

    Connections {
        target: page.main
        function onFocusSearchRequested() { searchField.focusInput() }
        function onSearchTextChanged() { if (searchField.text !== page.main.searchText) { searchField.text = page.main.searchText } }
        function onSelectedPathChanged() {
            const all = page.main.filtered()
            entryList.currentIndex = all.findIndex(entry => entry.path === page.main.selectedPath)
        }
        function onEntriesChanged() {
            if (page.main.entries.length === 0) {
                entryList.currentIndex = -1
                entryList.positionViewAtBeginning()
                entryList.contentY = 0
            }
        }
    }
    Shortcut {
        sequence: "Ctrl+A"
        enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
        onActivated: main.selectAllVisible()
    }
    Shortcut {
        sequence: "Down"
        enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
        onActivated: page.moveByKeyboard(1, false)
    }
    Shortcut {
        sequence: "Up"
        enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
        onActivated: page.moveByKeyboard(-1, false)
    }
    Shortcut {
        sequence: "Shift+Down"
        enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
        onActivated: page.moveByKeyboard(1, true)
    }
    Shortcut {
        sequence: "Shift+Up"
        enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
        onActivated: page.moveByKeyboard(-1, true)
    }

    ColumnLayout {
        id: pageLayout
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, 1080)
        spacing: theme.spaceS

        Rectangle {
            id: setupCard
            objectName: "nextSteps"
            readonly property string shortcutText: main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : main.settings.shortcutDefault || "Super+Shift+P"
            readonly property bool phoneLeft: main.devices.length <= 1
            readonly property bool browserLeft: page.pairedBrowsers === 0
            readonly property bool importLeft: main.entries.length === 0
            readonly property bool shortcutLeft: ["bound", "pending"].indexOf(main.settings.shortcutState) < 0
            readonly property bool autostartLeft: !main.settings.autostart && !main.settings.autostartManaged
            readonly property string firstLeft: phoneLeft ? "phone" : browserLeft ? "browser" : importLeft ? "import" : shortcutLeft ? "shortcut" : "autostart"
            readonly property bool oneAtATime: main.height < 600
            readonly property bool anyLeft: phoneLeft || browserLeft || importLeft || shortcutLeft || autostartLeft
            visible: !main.settings.setupDone && main.status.recovery !== true && anyLeft && !main.editing && !main.creatingEntry
            onVisibleChanged: if (visible) page.loadNextSteps()
            Component.onCompleted: if (visible) page.loadNextSteps()
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? setupColumn.implicitHeight + 2 * theme.spaceL : 0
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.mid
            ColumnLayout {
                id: setupColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: theme.spaceL
                spacing: theme.spaceM
                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceS
                    Label { objectName: "nextStepsTitle"; Layout.fillWidth: true; text: qsTr("Next steps"); color: theme.windowText; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
                    OverlayButton { objectName: "setupDismiss"; variant: "quiet"; compact: true; iconName: "close"; iconSize: 12; text: qsTr("Hide"); hint: qsTr("Hide these steps. Settings can show them again."); onClicked: main.api.dismissSetup() }
                }
                Repeater {
                    model: [
                        { "id": "phone", "icon": "devices", "left": setupCard.phoneLeft, "title": qsTr("Add your phone"), "detail": qsTr("Your passwords on your phone too, kept in sync."), "action": qsTr("Add a phone") },
                        { "id": "browser", "icon": "globe", "left": setupCard.browserLeft, "title": qsTr("Fill passwords in your browser"), "detail": qsTr("Install the Tessera extension for Firefox or Brave."), "action": qsTr("Set up") },
                        { "id": "import", "icon": "transfer", "left": setupCard.importLeft, "title": qsTr("Bring your passwords"), "detail": qsTr("Import them from another password manager or a browser."), "action": qsTr("Import") },
                        { "id": "shortcut", "icon": "keyboard", "left": setupCard.shortcutLeft, "title": qsTr("Open Tessera from anywhere"), "detail": main.settings.shortcutBackend === "manual" ? qsTr("Bind a key to %1 in your desktop settings.").arg("tessera-desktop --quick") : qsTr("With %1, in any app.").arg(Shown.combination(setupCard.shortcutText)), "action": main.settings.shortcutBackend === "manual" ? "" : qsTr("Turn on") },
                        { "id": "autostart", "icon": "power", "left": setupCard.autostartLeft, "title": qsTr("Start Tessera when you log in"), "detail": qsTr("So the shortcut and the browser extension always work."), "action": qsTr("Turn on") }
                    ]
                    delegate: RowLayout {
                        required property var modelData
                        objectName: "nextStep:" + modelData.id
                        visible: modelData.left && (!setupCard.oneAtATime || modelData.id === setupCard.firstLeft)
                        Layout.fillWidth: true
                        spacing: theme.spaceL
                        Icon { name: modelData.icon; color: theme.placeholderText; size: 16; Layout.alignment: Qt.AlignVCenter }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: modelData.title; color: theme.windowText; font.pixelSize: theme.fontSmall; font.weight: Font.DemiBold }
                            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: modelData.detail; color: theme.placeholderText; font.pixelSize: theme.fontCaption }
                        }
                        OverlayButton {
                            objectName: "nextStepAction:" + modelData.id
                            visible: modelData.action.length > 0
                            compact: true
                            text: modelData.action
                            Layout.alignment: Qt.AlignVCenter
                            onClicked: page.nextStep(modelData.id)
                        }
                    }
                }
            }
        }

        Rectangle {
            objectName: "recoveryBanner"
            visible: main.status.recovery === true
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? recoveryColumn.implicitHeight + 20 : 0
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.warning
            ColumnLayout {
                id: recoveryColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: theme.spaceL
                spacing: theme.spaceS
                Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Recover changes"); color: theme.warning; font.pixelSize: theme.fontSmall; font.weight: Font.DemiBold }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("The master password was changed on two devices at the same moment. Some changes on this computer were saved under the other password.")
                    color: theme.windowText
                    font.pixelSize: theme.fontCaption
                }
                OverlayButton { objectName: "recoveryBannerButton"; compact: true; variant: "primary"; text: qsTr("Recover changes…"); onClicked: main.openRecovery() }
            }
        }

        Label {
            objectName: "listHiddenWarning"
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.WordWrap
            text: !main.status.hidden || !main.status.hiddenStatus ? "" : [
                main.status.hiddenStatus.waitingForDevices ? main.waitingText(main.status.hiddenStatus.waitingFor) : "",
                main.status.hiddenStatus.weakerDeniability ? qsTr("This hidden space is getting large. Someone who studies your vault could suspect it is there.") : ""
            ].filter(line => line.length > 0).join("\n")
            color: theme.warningText
            font.pixelSize: theme.fontBody
        }

        SearchBox {
            id: searchField
            objectName: "mainSearch"
            Layout.fillWidth: true
            placeholder: qsTr("Search")
            shortcut: main.shortcuts.search
            onPreviousRequested: function() { main.moveSelection(-1, false) }
            onEdited: function(text) { main.searchText = text }
            onEscapePressed: function() {
                searchField.clear()
                main.searchText = ""
                entryList.pointerFocus = false
                entryList.forceActiveFocus()
            }
            onNextRequested: function() { main.moveSelection(1, false) }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: main.selectedPaths.length === 0
            spacing: main.width < 980 ? theme.spaceXs : theme.spaceS
            ChipStrip {
                id: groupStrip
                objectName: "mainGroupStrip"
                prefix: "maingroup"
                Layout.fillWidth: true
                Layout.preferredHeight: 28
                model: Groups.buildGroups(main.entries, main.groupPaths, main.ungrouped).chips
                current: main.searchText.trim().length > 0 ? "" : main.currentGroup
                background: theme.window
                reorderable: true
                onPicked: name => {
                    if (main.searchText.length > 0) {
                        main.searchText = ""
                    }
                    main.currentGroup = name
                    entryList.currentIndex = -1
                }
                onDropped: name => { main.currentGroup = name; main.moveSelectedTo(name === main.ungrouped ? "" : name) }
                onMoved: (from, to) => main.moveGroupChip(from, to)
            }
            OverlayButton {
                objectName: "mainNewEntryButton"
                variant: "quiet"
                iconName: "plus"
                Layout.preferredWidth: main.width < 980 ? 28 : 32
                Layout.preferredHeight: 28
                onClicked: main.startNew(main.currentGroup)
                hint: qsTr("New entry")
                shortcut: main.shortcuts.new
            }
            OverlayButton {
                id: groupMenuButton
                objectName: "groupMenuButton"
                variant: "quiet"
                iconName: "more"
                Layout.preferredWidth: main.width < 980 ? 28 : 32
                Layout.preferredHeight: 28
                onClicked: groupMenu.popup(groupMenuButton, groupMenuButton.width - groupMenu.width, groupMenuButton.height)
                hint: qsTr("Group menu")
                hintSuppressed: groupMenu.visible
            }
        }

        TesseraMenu {
            id: selectionMoveMenu
            objectName: "selectionMoveMenu"
            TesseraMenuItem {
                objectName: "selectionMoveGeneral"
                visible: main.selectionCommonGroup() !== ""
                text: qsTr("General")
                onTriggered: main.moveSelectedTo("")
            }
            Instantiator {
                model: main.selectionMoveGroups()
                delegate: TesseraMenuItem {
                    required property string modelData
                    objectName: "selectionMoveGroup:" + modelData
                    text: modelData
                    onTriggered: main.moveSelectedTo(modelData)
                }
                onObjectAdded: (index, object) => selectionMoveMenu.insertItem(index + 1, object)
                onObjectRemoved: (index, object) => selectionMoveMenu.removeItem(object)
            }
            TesseraMenuSeparator {}
            TesseraMenuItem {
                objectName: "selectionMoveNewGroup"
                text: qsTr("New group…")
                onTriggered: main.createGroupFromMenu(true)
            }
        }

        TesseraMenu {
            id: groupMenu
            objectName: "groupMenu"
            TesseraMenuItem {
                objectName: "groupNewEntry"
                enabled: main.currentGroup.length > 0
                text: qsTr("New entry here")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: page.groupHint(main.currentGroup)
                onTriggered: main.startNew(main.currentGroup)
            }
            TesseraMenuItem {
                readonly property bool actionable: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped && main.groupList().indexOf(main.currentGroup) >= 0
                objectName: "groupChooseEntries"
                enabled: actionable
                text: qsTr("Choose entries…")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: page.groupHint(main.currentGroup)
                onTriggered: main.chooseEntriesFor(main.currentGroup)
            }
            TesseraMenuItem {
                readonly property bool actionable: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped && main.groupList().indexOf(main.currentGroup) >= 0
                objectName: "groupRename"
                enabled: actionable
                text: qsTr("Rename")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: page.groupHint(main.currentGroup)
                onTriggered: main.renameGroupFromMenu(main.currentGroup)
            }
            TesseraMenuItem { objectName: "groupCreate"; text: qsTr("New group…"); onTriggered: main.createGroupFromMenu() }
            TesseraMenuSeparator {}
            TesseraMenuItem {
                objectName: "groupMoveUp"
                enabled: main.groupList().indexOf(main.currentGroup) > 0
                text: qsTr("Move up")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: qsTr("Already the first group")
                onTriggered: main.moveCurrentGroup(-1)
            }
            TesseraMenuItem {
                objectName: "groupMoveDown"
                enabled: main.groupList().indexOf(main.currentGroup) >= 0 && main.groupList().indexOf(main.currentGroup) < main.groupList().length - 1
                text: qsTr("Move down")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: qsTr("Already the last group")
                onTriggered: main.moveCurrentGroup(1)
            }
            TesseraMenuSeparator {}
            TesseraMenuItem {
                readonly property bool actionable: main.currentGroup.length > 0 && main.groupList().indexOf(main.currentGroup) >= 0
                objectName: "groupDelete"
                danger: true
                enabled: actionable
                text: qsTr("Delete group")
                ToolTip.visible: hovered && !enabled
                ToolTip.delay: 300
                ToolTip.text: page.groupHint(main.currentGroup)
                onTriggered: main.deleteGroupFromMenu(main.currentGroup)
            }
        }

        RowLayout {
            objectName: "selectionBar"
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? implicitHeight : 0
            visible: main.selectedPaths.length > 0
            spacing: theme.spaceS
            Label {
                objectName: "selectionCount"
                text: qsTr("%1 selected").arg(main.selectedPaths.length)
                color: theme.windowText
                font.pixelSize: theme.fontSmall
            }
            OverlayButton {
                objectName: "selectionSelectAll"
                variant: "quiet"
                text: qsTr("Select all")
                compact: true
                onClicked: main.selectAllVisible()
            }
            OverlayButton {
                id: selectionMoveButton
                objectName: "selectionMove"
                variant: "quiet"
                text: qsTr("Move to group")
                compact: true
                onClicked: selectionMoveMenu.popup(selectionMoveButton, 0, selectionMoveButton.height)
            }
            OverlayButton {
                objectName: "selectionTrash"
                variant: "danger"
                text: qsTr("Move to trash")
                compact: true
                onClicked: { main.deleteSelected(); entryList.forceActiveFocus() }
            }
            Item { Layout.fillWidth: true; Layout.minimumWidth: 0 }
            OverlayButton {
                objectName: "selectionClear"
                variant: "quiet"
                text: qsTr("Cancel")
                compact: true
                onClicked: { main.clearSelection(); entryList.forceActiveFocus() }
            }
        }

        RowLayout {
            id: split
            visible: main.filtered().length > 0 || main.editing || main.creatingEntry || main.searchBusy()
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: main.width < 980 ? theme.spaceS : theme.spaceXl

            ColumnLayout {
                Layout.minimumWidth: main.width < 980 ? 220 : 280
                Layout.preferredWidth: main.width < 980 ? Math.max(220, Math.min(300, Math.round(split.width * 0.45))) : 320
                Layout.maximumWidth: main.width < 980 ? 300 : 360
                Layout.fillHeight: true
                spacing: theme.spaceM

                Item {
                    id: listBox
                    Layout.fillWidth: true
                    Layout.fillHeight: main.filtered().length > 0
                    Rectangle {
                        objectName: "entryListFocus"
                        anchors.fill: entryList
                        visible: entryList.activeFocus && !entryList.pointerFocus
                        color: "transparent"
                        radius: theme.radiusM
                        border.width: 1
                        border.color: theme.highlight
                        z: 1
                    }
                    ListView {
                        id: entryList
                        property bool pointerFocus: false
                        objectName: "mainEntryList"
                        anchors.fill: parent
                        anchors.leftMargin: -theme.spaceM
                        clip: true
                        ScrollBar.vertical: TesseraScrollBar {}
                        spacing: theme.spaceXxs
                        model: main.filtered()
                        currentIndex: -1
                        activeFocusOnTab: true
                        Accessible.role: Accessible.List
                        Accessible.name: qsTr("Passwords")
                        boundsBehavior: Flickable.StopAtBounds
                        onActiveFocusChanged: if (!activeFocus) pointerFocus = false
                        Keys.onPressed: function(event) {
                            pointerFocus = false
                            if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                                main.moveSelection(event.key === Qt.Key_Down ? 1 : -1, (event.modifiers & Qt.ShiftModifier) !== 0)
                                event.accepted = true
                            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                if (main.selectedPath.length > 0) {
                                    main.selectEntry(main.selectedPath)
                                } else if (main.filtered().length > 0) {
                                    main.moveSelection(1, false)
                                }
                                event.accepted = true
                            } else if (event.key === Qt.Key_Delete) {
                                main.deleteSelected()
                                event.accepted = true
                            } else if ((event.key === Qt.Key_Left || event.key === Qt.Key_Right) && event.modifiers === Qt.NoModifier) {
                                main.cardPageRequested(event.key === Qt.Key_Left ? 0 : 1)
                                event.accepted = true
                            }
                        }
                        DropArea {
                            anchors.fill: parent
                            keys: ["text/plain"]
                            onDropped: drop => { main.currentGroup = "" }
                        }
                        delegate: Rectangle {
                            id: maskRow
                            required property var modelData
                            required property int index
                            readonly property bool selected: main.selectedPaths.indexOf(modelData.path) >= 0 || main.selectedPath === modelData.path
                            readonly property bool selecting: main.selectedPaths.length > 0
                            readonly property bool ticked: main.selectedPaths.indexOf(modelData.path) >= 0
                            readonly property var entryTags: (modelData.tags || "").split(",").filter(tag => theme.tagOrder.indexOf(tag) >= 0).map(tag => ({ "key": tag, "label": theme.tagLabel(tag), "tint": theme.tagTint(tag) }))
                            readonly property string tagNames: entryTags.map(tag => tag.label).join(", ")
                            objectName: "entryRow:" + modelData.title
                            width: entryList.width
                            height: 50
                            radius: theme.radiusM
                            color: selected ? theme.selection : rowMouse.pressed ? theme.mid : rowMouse.containsMouse ? theme.midlight : "transparent"
                            border.width: main.selectedPath === modelData.path && !selecting ? 1 : 0
                            border.color: theme.highlight
                            Accessible.role: Accessible.Button
                            Accessible.name: modelData.title + (modelData.username ? ", " + modelData.username : "") + (tagNames.length > 0 ? ", " + tagNames : "")
                            Accessible.onPressAction: maskRow.pickRow(0)

                            function pickRow(modifiers) {
                                if (modifiers & Qt.ControlModifier) {
                                    const next = main.selectedPaths.slice()
                                    const at = next.indexOf(maskRow.modelData.path)
                                    if (at >= 0) {
                                        next.splice(at, 1)
                                    } else {
                                        next.push(maskRow.modelData.path)
                                    }
                                    main.selectedPaths = next
                                } else if (modifiers & Qt.ShiftModifier && main.selectedPath.length > 0) {
                                    const all = main.filtered()
                                    const from = all.findIndex(entry => entry.path === main.selectedPath)
                                    const to = all.findIndex(entry => entry.path === maskRow.modelData.path)
                                    if (from >= 0 && to >= 0) {
                                        const range = all.slice(Math.min(from, to), Math.max(from, to) + 1).map(entry => entry.path)
                                        main.selectedPaths = range
                                    }
                                } else {
                                    main.selectedPaths = []
                                    entryList.currentIndex = maskRow.index
                                    main.selectEntry(maskRow.modelData.path)
                                }
                                entryList.pointerFocus = true
                                entryList.forceActiveFocus()
                            }

                            EntryIcon {
                                id: rowIcon
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceM
                                anchors.verticalCenter: parent.verticalCenter
                                title: maskRow.modelData.title
                                source: maskRow.modelData.icon || ""
                                size: 28
                            }
                            Column {
                                anchors.left: rowIcon.right
                                anchors.leftMargin: theme.spaceL
                                anchors.right: parent.right
                                anchors.rightMargin: maskRow.selecting ? 36 : theme.spaceM
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: theme.spaceXxs
                                Row {
                                    width: parent.width
                                    spacing: theme.spaceXs
                                    Label {
                                        id: entryTitle
                                        objectName: "entryTitle"
                                        text: maskRow.modelData.title
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        elide: Text.ElideRight
                                        width: Math.max(0, Math.min(implicitWidth, parent.width - (tagRow.visible ? tagRow.width + parent.spacing : 0)))
                                    }
                                    Row {
                                        id: tagRow
                                        objectName: "entryTagRow"
                                        visible: maskRow.entryTags.length > 0
                                        spacing: theme.spaceXs
                                        readonly property real titleRoom: Math.min(entryTitle.implicitWidth, parent.width * 0.5)
                                        width: Math.min(implicitWidth, Math.max(0, parent.width - titleRoom - parent.spacing))
                                        clip: true
                                        Repeater {
                                            model: maskRow.entryTags
                                            Rectangle {
                                                required property var modelData
                                                readonly property color tint: modelData.tint
                                                objectName: "entryTag:" + modelData.key
                                                width: tagLabel.implicitWidth + 2 * theme.spaceS
                                                height: 18
                                                radius: theme.radiusS
                                                color: Qt.rgba(tint.r, tint.g, tint.b, 0.14)
                                                border.width: 1
                                                border.color: Qt.rgba(tint.r, tint.g, tint.b, 0.28)
                                                Label {
                                                    id: tagLabel
                                                    anchors.centerIn: parent
                                                    text: modelData.label
                                                    color: parent.tint
                                                    font.pixelSize: theme.fontTiny
                                                }
                                            }
                                        }
                                    }
                                }
                                Label {
                                    objectName: "entrySubtitle"
                                    readonly property string searchingGroup: main.searchText.trim().length > 0 && maskRow.modelData.group ? maskRow.modelData.group : ""
                                    text: searchingGroup.length > 0 ? (maskRow.modelData.username ? searchingGroup + " · " + maskRow.modelData.username : searchingGroup) : (maskRow.modelData.ending || maskRow.modelData.username || "")
                                    visible: text.length > 0
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontCaption
                                    elide: Text.ElideRight
                                    width: parent.width
                                }
                            }
                            Rectangle {
                                visible: maskRow.selecting
                                anchors.right: parent.right
                                anchors.rightMargin: theme.spaceM
                                anchors.verticalCenter: parent.verticalCenter
                                width: 20
                                height: 20
                                radius: width / 2
                                color: maskRow.ticked ? theme.highlight : "transparent"
                                border.width: maskRow.ticked ? 0 : 1.5
                                border.color: maskRow.ticked ? theme.highlight : theme.placeholderText
                                Icon {
                                    anchors.centerIn: parent
                                    visible: maskRow.ticked
                                    name: "check"
                                    color: theme.highlightedText
                                    size: 12
                                }
                            }
                            MouseArea {
                                id: rowMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                acceptedButtons: Qt.LeftButton | Qt.RightButton
                                onPressed: function(mouse) { maskRow.pressPoint = Qt.point(mouse.x, mouse.y); maskRow.dragging = false }
                                onPositionChanged: function(mouse) {
                                    if (pressed && !maskRow.dragging && Math.abs(mouse.x - maskRow.pressPoint.x) + Math.abs(mouse.y - maskRow.pressPoint.y) > 14) {
                                        maskRow.dragging = true
                                    }
                                }
                                onReleased: maskRow.dragging = false
                                onClicked: function(event) {
                                    if (maskRow.dragging) {
                                        return
                                    }
                                    if (event.button === Qt.RightButton) {
                                        if (main.selectedPaths.indexOf(maskRow.modelData.path) < 0) {
                                            main.selectedPaths = [maskRow.modelData.path]
                                            main.selectedPath = maskRow.modelData.path
                                            main.selectEntry(maskRow.modelData.path)
                                        }
                                        entryMenu.popup()
                                        return
                                    }
                                    maskRow.pickRow(event.modifiers)
                                }
                            }
                            Keys.onPressed: function(event) {
                                if (event.key === Qt.Key_Space) {
                                    main.selectedPaths = [maskRow.modelData.path]
                                    main.selectEntry(maskRow.modelData.path)
                                    event.accepted = true
                                }
                            }
                            property bool dragging: false
                            property point pressPoint
                            Drag.active: dragging
                            Drag.dragType: Drag.Automatic
                            Drag.mimeData: { "text/plain": main.selectedPaths.length > 1 ? main.selectedPaths.join("\n") : maskRow.modelData.path }
                            onDraggingChanged: {
                                if (dragging && main.selectedPaths.indexOf(maskRow.modelData.path) < 0) {
                                    main.selectedPaths = [maskRow.modelData.path]
                                }
                            }
                            TesseraMenu {
                                id: entryMenu
                                objectName: "entryMenu"
                                TesseraMenuItem { objectName: "entryEdit"; visible: main.selectedPaths.length <= 1; text: qsTr("Edit"); onTriggered: main.startEdit() }
                                TesseraMenu { id: moveMenu; objectName: "moveToMenu"; title: qsTr("Move to group");
                                    Repeater {
                                        model: main.selectionMoveGroups()
                                        delegate: TesseraMenuItem { required property var modelData; required property int index; text: modelData; onTriggered: main.moveSelectedTo(modelData) }
                                    }
                                    TesseraMenuSeparator {}
                                    TesseraMenuItem { objectName: "moveToNewGroup"; text: qsTr("New group…"); onTriggered: main.createGroupFromMenu(true) }
                                    TesseraMenuItem { visible: main.selectionCommonGroup() !== ""; text: qsTr("General"); onTriggered: main.moveSelectedTo("") }
                                }
                                TesseraMenuItem { objectName: "entryTrash"; text: qsTr("Move to trash"); onTriggered: main.deleteSelected() }
                            }
                        }
                    }
                }
            }

            EntryPane {
                id: entryPane
                main: page.main
                objectName: "detailsPane"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumWidth: main.width < 980 ? 240 : 320
            }
        }

        EmptyState {
            objectName: "mainEmptyState"
            visible: !split.visible
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property bool searching: main.searchText.trim().length > 0
            readonly property bool emptyVault: main.entries.length === 0
            readonly property bool namedGroup: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped
            readonly property bool inGroup: !searching && namedGroup && main.entries.length > 0
            iconName: emptyVault ? "lock" : inGroup ? "plus" : "search"
            iconColor: emptyVault || inGroup ? theme.highlight : theme.placeholderText
            title: emptyVault ? qsTr("No passwords yet") : searching ? qsTr("Nothing matches “%1”").arg(main.searchText.trim()) : namedGroup ? qsTr("Nothing here yet") : main.currentGroup === main.ungrouped ? qsTr("Nothing in General yet") : qsTr("No matches")
            text: emptyVault ? qsTr("Add your first login, or just sign in somewhere as usual and Tessera will offer to save it.") : inGroup ? qsTr("Move existing entries here or add a new one.") : ""
            actionText: emptyVault ? qsTr("Add a login") : inGroup ? qsTr("Choose entries…") : ""
            actionObjectName: "emptyChooseEntries"
            secondaryText: inGroup ? qsTr("New entry here") : ""
            secondaryObjectName: "emptyNewEntry"
            onActionTriggered: if (emptyVault) { main.startNew("") } else { main.chooseEntriesFor(main.currentGroup) }
            onSecondaryTriggered: main.startNew(main.currentGroup)
        }
    }

    ChooseEntriesDialog {
        main: page.main
    }

    GroupNameDialog {
        main: page.main
    }
}
