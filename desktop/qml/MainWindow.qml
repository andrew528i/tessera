import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQuick.Window
import "Groups.js" as Groups

Window {
    id: main
    objectName: "mainWindow"
    width: 980
    height: 660
    minimumWidth: 720
    minimumHeight: 480
    visible: api ? api.mainVisible : false
    title: "Tessera"
    color: theme.window
    property var api: null
    property string section: api ? api.mainSection : "passwords"
    property var settings: ({})
    property var status: ({})
    property var entries: []
    property var groupPaths: []
    property var currentGroup: ""
    property string searchText: ""
    property string selectedPath: ""
    property var selectedPaths: []
    property var detailsEntry: ({})
    property var detailsFields: []
    property var detailsTotp: ""
    property double detailsExpires: 0
    property int detailsPeriod: 30
    property string detailsTab: "details"
    property var historyVersions: []
    property var devices: []
    property var trash: []
    property var health: ({ "reused": [], "weak": [] })
    property var listen: ({ "enabled": false, "managed": false, "address": "", "port": 7700 })
    property var invite: null
    property var baselineDevices: []
    property string joiningName: ""
    property string joiningResult: ""
    property bool editing: false
    property bool creatingEntry: false
    property bool chooseEntriesOpen: false
    property string chooseGroup: ""
    property var chooseTicked: ({})
    property string messageText: ""
    property bool messageError: false
    property double messageUntil: 0
    property string welcomeMode: "choices"
    property var welcomeError: ""
    property string dialogName: ""
    property string renameDeviceFingerprint: ""
    property bool renameDeviceOpen: false
    property string removeDeviceFingerprint: ""
    property bool removeDeviceOpen: false
    property bool emptyTrashOpen: false
    property string purgePath: ""
    property bool purgeOpen: false
    property bool changePasswordOpen: false
    property bool recordingShortcut: false
    property string recordedShortcut: ""
    property string lastError: ""
    property bool wizardBusy: false
    readonly property string ungrouped: "\u0000general"
    readonly property color errorColor: theme.danger
    readonly property var languages: [["system", "System default"], ["en", "English"], ["de", "Deutsch"], ["es", "Español"], ["fr", "Français"], ["it", "Italiano"], ["ja", "日本語"], ["pl", "Polski"], ["pt_BR", "Português (Brasil)"], ["ru", "Русский"]]
    readonly property var lockChoices: [[15, "15 minutes"], [60, "1 hour"], [240, "4 hours"], [1440, "24 hours"], [0, "Never"]]
    readonly property var clipboardChoices: [[15, "15 seconds"], [30, "30 seconds"], [60, "1 minute"], [120, "2 minutes"]]
    readonly property var generatorStyles: [["strong", "Strong"], ["words", "Words"], ["pin", "PIN"], ["letters", "Letters"], ["symbols", "Symbols"]]
    readonly property var generatorLengths: api ? JSON.parse(api.generatorLengths) : ({})
    readonly property var sectionNames: [["passwords", "Passwords"], ["devices", "Devices"], ["health", "Password health"], ["activity", "Activity"], ["importExport", "Import/Export"], ["trash", "Trash"], ["settings", "Settings"]]

    TesseraPalette { id: theme }
    TesseraPalette { id: palette }
    palette.window: theme.window
    palette.windowText: theme.windowText
    palette.base: theme.base
    palette.alternateBase: theme.midlight
    palette.text: theme.windowText
    palette.button: theme.button
    palette.buttonText: theme.buttonText
    palette.brightText: theme.highlightedText
    palette.highlight: theme.highlight
    palette.highlightedText: theme.highlightedText
    palette.accent: theme.highlight
    palette.placeholderText: theme.placeholderText
    palette.light: theme.midlight
    palette.midlight: theme.midlight
    palette.mid: theme.mid
    palette.dark: theme.mid
    palette.shadow: "#000000"
    palette.toolTipBase: theme.base
    palette.toolTipText: theme.windowText
    palette.disabled.text: theme.faint
    palette.disabled.buttonText: theme.faint
    palette.disabled.windowText: theme.faint

    Settings {
        id: geometry
    }

    Connections {
        target: main.api
        ignoreUnknownSignals: true
        function onSettingsChanged() { main.reloadSettings() }
        function onStatusChanged() { main.reloadStatus() }
    }

    Component.onCompleted: {
        main.width = Number(geometry.value("width", 980))
        main.height = Number(geometry.value("height", 660))
        const x = Number(geometry.value("x", -1))
        const y = Number(geometry.value("y", -1))
        if (x >= 0 && y >= 0) {
            main.x = x
            main.y = y
        }
        reloadSettings()
        reloadStatus()
    }

    onClosing: function(close) {
        close.accepted = false
        geometry.setValue("x", main.x)
        geometry.setValue("y", main.y)
        geometry.setValue("width", main.width)
        geometry.setValue("height", main.height)
        main.api.closeMain()
        if (!main.api.trayAvailable() && !main.settings.backgroundNotified) {
            main.api.notify(qsTr("Tessera keeps running in the background. Open it with the shortcut or from the application menu."))
            main.api.markBackgroundNotified()
        }
    }

    onSectionChanged: openSection(section)

    function reloadSettings() {
        if (!api) {
            return
        }
        settings = JSON.parse(api.settingsJson())
        if (status.known === undefined) {
            reloadStatus()
        }
    }

    function reloadStatus() {
        if (!api) {
            return
        }
        status = JSON.parse(api.statusJson())
    }

    function openSection(name) {
        if (name === "welcome") {
            section = "passwords"
            welcomeMode = "choices"
            return
        }
        if (name === "devices") {
            refreshDevices()
        } else if (name === "trash") {
            api.loadTrash()
        } else if (name === "health") {
            api.loadHealth()
        } else if (name === "activity") {
            api.loadActivity()
        } else if (name === "settings") {
            api.loadListen()
        } else if (name === "passwords") {
            refreshDevicesIfJoining()
        }
    }

    function showMessage(text, error) {
        messageText = text || ""
        messageError = !!error
        messageUntil = Date.now() + 6000
        messageTimer.restart()
    }

    function selectSection(name) {
        section = name
        api.openMain(name)
    }

    function setEntries(list, groups) {
        entries = list.map(entry => Object.assign({ "tags": "", "sites": "", "iconQuality": 0 }, entry))
        groupPaths = groups !== undefined && groups !== null ? groups : []
        const built = Groups.buildGroups(entries, groupPaths, ungrouped)
        if (currentGroup && currentGroup !== ungrouped && built.groups.indexOf(currentGroup) < 0) {
            currentGroup = ""
        }
        if (detailsEntry.path && !entries.some(entry => entry.path === detailsEntry.path) && !editing) {
            detailsEntry = ({})
        }
    }

    function filtered() {
        return Groups.filterEntries(entries, searchText, (candidates, query) => api.searchEntries(JSON.stringify(candidates), query), currentGroup, ungrouped, "")
    }

    function groupList() {
        return Groups.buildGroups(entries, groupPaths, ungrouped).groups
    }

    function selectEntry(path) {
        selectedPath = path
        detailsEntry = entries.find(entry => entry.path === path) || ({})
        detailsTab = "details"
        detailsFields = []
        lastError = ""
        api.loadDetails(path, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
    }

    function setDetails(path, fields, attachments, totp, validUntil) {
        if (path !== selectedPath) {
            return
        }
        detailsFields = fields
        detailsTotp = totp || ""
        detailsExpires = validUntil || 0
        if (messageText.length === 0 || !messageError) {
            lastError = ""
        }
    }

    function itemById(id) {
        return entries.find(entry => entry.path === id) || ({})
    }

    function openEntryById(id) {
        section = "passwords"
        selectedPath = id
        const entry = itemById(id)
        if (entry.path) {
            selectEntry(id)
        }
    }

    function startNew(group) {
        if (!api) {
            return
        }
        creatingEntry = true
        editing = false
        api.editEntry("")
    }

    function startEdit() {
        if (!selectedPath) {
            return
        }
        creatingEntry = false
        editing = true
        api.editEntry(selectedPath)
    }

    function setEditorValues(path, values, snapshot) {
        const entry = path && path.length > 0 ? itemById(path) : {}
        editorForm.start(entry && entry.path ? entry : {}, !(path && path.length > 0))
        editorForm.setValues(values || {}, snapshot || "")
        if (path && path.length > 0) {
            editorForm.originalPath = path
            editorForm.creating = false
        }
        if (editing || creatingEntry) {
            section = "passwords"
        }
    }

    function setEditorTotp(uri) {
        editorForm.setTotp(uri)
    }

    function editorSaved(path) {
        editing = false
        creatingEntry = false
        selectedPath = path
        detailsEntry = ({ "path": path })
        detailsFields = []
        detailsTab = "details"
        editorForm.reset()
    }

    function handleScreen(screen, data) {
        if (screen === "devices") {
            main.setDevices(data)
        } else if (screen === "invite") {
            main.showInvite(data)
        } else if (screen === "listen") {
            main.listen = data
        } else if (screen === "trash") {
            main.trash = data
        } else if (screen === "health") {
            main.health = data
        } else if (screen === "history") {
            main.historyVersions = data
        }
    }

    function cancelEditor() {
        editing = false
        creatingEntry = false
        editorForm.reset()
    }

    function deleteSelected() {
        const paths = selectedPaths.length > 0 ? selectedPaths : (selectedPath ? [selectedPath] : [])
        if (paths.length === 0) {
            return
        }
        api.deleteEntries(JSON.stringify(paths))
        selectedPaths = []
        if (paths.indexOf(selectedPath) >= 0) {
            selectedPath = ""
            detailsEntry = ({})
        }
    }

    function moveSelectedTo(group) {
        const paths = selectedPaths.length > 0 ? selectedPaths : (selectedPath ? [selectedPath] : [])
        if (paths.length === 0) {
            return
        }
        const moves = []
        const previous = []
        for (const path of paths) {
            const entry = itemById(path)
            moves.push({ "id": path, "group": groupId(group) })
            previous.push({ "id": path, "group": groupId(entry.group || "") })
        }
        api.moveEntries(JSON.stringify(moves), JSON.stringify(previous))
        selectedPaths = []
    }

    function groupId(name) {
        if (!name) {
            return null
        }
        const path = name.split(" / ").join("/")
        const found = groupIds[path]
        return found !== undefined ? found : null
    }
    property var groupIds: ({})

    function createGroupFromMenu() {
        groupDialogTitle = "New group"
        groupDialogEdit = false
        groupDialogOpen = true
    }
    property string groupDialogTitle: "New group"
    property bool groupDialogEdit: false
    property bool groupDialogOpen: false
    property string groupDialogName: ""

    function renameGroupFromMenu(name) {
        groupDialogTitle = "Rename group"
        groupDialogEdit = true
        groupDialogName = name
        groupDialogOpen = true
    }

    function submitGroupDialog() {
        const name = groupDialogName.trim()
        if (!name) {
            return
        }
        if (groupDialogEdit) {
            api.renameGroup(currentMenuGroup, name)
        } else {
            api.createGroup(name)
        }
        groupDialogOpen = false
    }

    function deleteGroupFromMenu(name) {
        api.deleteGroup(name)
    }

    function chooseEntriesFor(name) {
        chooseGroup = name
        const ticked = {}
        for (const entry of entries) {
            if (entry.group === name || (entry.group && entry.group.startsWith(name + " / "))) {
                ticked[entry.path] = true
            }
        }
        chooseTicked = ticked
        chooseEntriesOpen = true
    }

    function chooseToggled(path) {
        const next = Object.assign({}, chooseTicked)
        if (next[path]) {
            delete next[path]
        } else {
            next[path] = true
        }
        chooseTicked = next
    }

    function chooseDelta() {
        let added = 0
        let removed = 0
        for (const entry of entries) {
            const member = entry.group === chooseGroup || (entry.group && entry.group.startsWith(chooseGroup + " / "))
            const ticked = !!chooseTicked[entry.path]
            if (ticked && !member) {
                added += 1
            } else if (!ticked && member) {
                removed += 1
            }
        }
        return { "added": added, "removed": removed }
    }

    function chooseOrder() {
        const others = entries.filter(entry => !member(entry))
        others.sort((left, right) => (left.group ? 1 : 0) - (right.group ? 1 : 0))
        const inside = entries.filter(entry => member(entry))
        return { "inside": inside, "others": others }
    }

    function member(entry) {
        return entry.group === chooseGroup || (entry.group && entry.group.startsWith(chooseGroup + " / "))
    }

    function saveChoose() {
        const moves = []
        const previous = []
        for (const entry of entries) {
            const was = member(entry)
            const ticked = !!chooseTicked[entry.path]
            if (ticked !== was) {
                moves.push({ "id": entry.path, "group": ticked ? groupId(chooseGroup) : null })
                previous.push({ "id": entry.path, "group": groupId(entry.group || "") })
            }
        }
        if (moves.length > 0) {
            api.moveEntries(JSON.stringify(moves), JSON.stringify(previous))
        }
        chooseEntriesOpen = false
    }

    function refreshDevices() {
        api.loadDevices()
    }

    function refreshDevicesIfJoining() {
        if (invite !== null && joiningName.length > 0) {
            api.loadDevices()
        }
    }

    function setDevices(list) {
        devices = list || []
        if (invite !== null && baselineDevices.length >= 0) {
            const known = baselineDevices.map(device => device.fingerprint)
            const joined = devices.find(device => !device.this && known.indexOf(device.fingerprint) < 0)
            if (joined) {
                joiningResult = joined.name + " joined"
                joinedTimer.start()
            }
        }
    }

    function openAddDevice() {
        baselineDevices = devices.slice()
        invite = null
        joiningName = ""
        joiningResult = ""
        api.loadListen()
        addDeviceOpen = true
    }
    property bool addDeviceOpen: false

    function showInvite(data) {
        invite = data
        baselineDevices = devices.slice()
        pollTimer.restart()
    }

    function closeAddDevice() {
        addDeviceOpen = false
        invite = null
        joiningResult = ""
        pollTimer.stop()
        countdownTimer.stop()
        api.loadDevices()
    }

    function startRenameDevice(device) {
        renameDeviceFingerprint = device.fingerprint
        dialogName = device.name
        renameDeviceOpen = true
    }

    function startRemoveDevice(device) {
        removeDeviceFingerprint = device.fingerprint
        removeDeviceOpen = true
    }

    function restoreTrash(path) {
        api.restoreEntries(JSON.stringify([path]))
    }

    function timeAgo(millis) {
        return Groups.ago(Math.max(0, Math.floor((Date.now() - millis) / 1000)))
    }

    function trashDaysLeft(trashed) {
        const days = Math.floor((Date.now() - trashed) / 86400000)
        return Math.max(0, 30 - days)
    }

    function openHistory() {
        detailsTab = "history"
        api.loadHistory(selectedPath)
    }

    function restoreVersion(version) {
        api.revertVersion(selectedPath, JSON.stringify(version))
        detailsTab = "details"
    }

    function setProfileBusy(busy) {
        wizardBusy = busy
        if (busy) {
            wizardError = ""
        }
    }
    property string wizardError: ""



    property string restoreData: ""
    property string restoreFileName: ""

    function copy(text, label) {
        api.copyValue(text, label || "Copied", Date.now() / 1000 + 15, true)
        showMessage(label || "Copied", false)
    }

    function recordShortcutKey(event) {
        let modifier = ""
        const mods = event.modifiers
        const key = event.key
        if (key === Qt.Key_Control || key === Qt.Key_Shift || key === Qt.Key_Alt || key === Qt.Key_Meta || key === Qt.Key_Super_L || key === Qt.Key_Super_R) {
            return
        }
        const meta = (mods & Qt.MetaModifier) !== 0 || (mods & Qt.ControlModifier) !== 0 && false
        if ((mods & Qt.MetaModifier) !== 0) {
            modifier += "Meta+"
        }
        if ((mods & Qt.ControlModifier) !== 0) {
            modifier += "Ctrl+"
        }
        if ((mods & Qt.AltModifier) !== 0) {
            modifier += "Alt+"
        }
        if ((mods & Qt.ShiftModifier) !== 0) {
            modifier += "Shift+"
        }
        if (modifier.length === 0) {
            return
        }
        let name = ""
        if (key >= Qt.Key_A && key <= Qt.Key_Z) {
            name = String.fromCharCode(key)
        } else if (key >= Qt.Key_0 && key <= Qt.Key_9) {
            name = String.fromCharCode(key)
        } else if (key >= Qt.Key_F1 && key <= Qt.Key_F12) {
            name = "F" + (key - Qt.Key_F1 + 1)
        } else {
            const names = {}
            names[Qt.Key_Space] = "Space"
            names[Qt.Key_Escape] = "Escape"
            names[Qt.Key_Tab] = "Tab"
            names[Qt.Key_Return] = "Return"
            names[Qt.Key_Enter] = "Return"
            names[Qt.Key_Backspace] = "Backspace"
            names[Qt.Key_Delete] = "Delete"
            names[Qt.Key_Insert] = "Insert"
            names[Qt.Key_Home] = "Home"
            names[Qt.Key_End] = "End"
            names[Qt.Key_PageUp] = "PageUp"
            names[Qt.Key_PageDown] = "PageDown"
            names[Qt.Key_Up] = "Up"
            names[Qt.Key_Down] = "Down"
            names[Qt.Key_Left] = "Left"
            names[Qt.Key_Right] = "Right"
            names[Qt.Key_Print] = "Print"
            name = names[key] || ""
        }
        if (name.length > 0) {
            recordedShortcut = modifier + name
        }
    }

    Timer { id: messageTimer; interval: 6000; onTriggered: main.messageText = "" }
    Timer { id: pollTimer; interval: 2000; repeat: true; onTriggered: main.refreshDevicesIfJoining() }
    Timer { id: countdownTimer; interval: 1000; repeat: true; running: main.invite !== null; onTriggered: main.invite = main.invite }
    Timer { id: joinedTimer; interval: 1600; onTriggered: main.closeAddDevice() }
    Timer { id: statusTimer; interval: 30000; repeat: true; running: true; onTriggered: main.api.requestStatus() }

    Shortcut { sequence: "Ctrl+F"; enabled: main.visible; onActivated: { main.section = "passwords"; searchField.forceActiveFocus() } }
    Shortcut { sequence: "Ctrl+N"; enabled: main.visible; onActivated: main.startNew("") }
    Shortcut { sequence: "Ctrl+E"; enabled: main.visible; onActivated: main.startEdit() }
    Shortcut { sequence: "Delete"; enabled: main.visible && main.section === "passwords" && !main.editing; onActivated: main.deleteSelected() }
    Shortcut { sequence: "Ctrl+,"; enabled: main.visible; onActivated: main.selectSection("settings") }
    Shortcut { sequence: "F5"; enabled: main.visible; onActivated: main.api.syncNow() }
    Shortcut { sequence: "Ctrl+L"; enabled: main.visible; onActivated: main.api.lock() }
    Shortcut { sequence: "Ctrl+W"; enabled: main.visible; onActivated: main.close() }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            id: sidebar
            objectName: "sidebar"
            Layout.preferredWidth: 208
            Layout.fillHeight: true
            color: theme.base
            border.width: 0

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 6

                Label {
                    text: "Tessera"
                    color: theme.windowText
                    font.pixelSize: 17
                    font.weight: Font.DemiBold
                    Layout.leftMargin: 8
                    Layout.topMargin: 4
                    Layout.bottomMargin: 6
                }

                Repeater {
                    model: main.sectionNames
                    delegate: Rectangle {
                        required property var modelData
                        required property int index
                        objectName: "section:" + modelData[0]
                        Layout.fillWidth: true
                        Layout.preferredHeight: 34
                        radius: 7
                        color: main.section === modelData[0] ? theme.selection : (sectionMouse.containsMouse ? theme.midlight : "transparent")
                        Label {
                            anchors.left: parent.left
                            anchors.leftMargin: 10
                            anchors.verticalCenter: parent.verticalCenter
                            text: modelData[1]
                            color: main.section === modelData[0] ? theme.windowText : theme.placeholderText
                            font.pixelSize: 13
                            font.weight: main.section === modelData[0] ? Font.DemiBold : Font.Normal
                        }
                        Accessible.role: Accessible.PageTab
                        Accessible.name: modelData[1]
                        MouseArea {
                            id: sectionMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: main.selectSection(modelData[0])
                        }
                    }
                }

                Item { Layout.fillHeight: true }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: theme.mid
                }

                Label {
                    objectName: "statusLine"
                    Layout.fillWidth: true
                    text: main.statusLine()
                    color: main.status.syncError ? theme.danger : theme.placeholderText
                    font.pixelSize: 11
                    wrapMode: Text.WordWrap
                    elide: Text.ElideRight
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    OverlayButton {
                        objectName: "sidebarLockButton"
                        Layout.fillWidth: true
                        text: main.status.unlocked ? "Lock" : "Unlock…"
                        onClicked: main.status.unlocked ? main.api.lock() : main.showUnlockPanel()
                        ToolTip.visible: hovered
                        ToolTip.text: "Ctrl+L"
                    }
                    OverlayButton {
                        objectName: "sidebarSyncButton"
                        Layout.fillWidth: true
                        text: main.status.syncing ? "Syncing…" : "Sync now"
                        enabled: !!main.status.unlocked && !main.status.syncing
                        onClicked: main.api.syncNow()
                        ToolTip.visible: hovered
                        ToolTip.text: "F5"
                    }
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                Rectangle {
                    id: messageBar
                    visible: main.messageText.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible ? 30 : 0
                    radius: 7
                    color: theme.base
                    Label {
                        objectName: "messageText"
                        anchors.left: parent.left
                        anchors.leftMargin: 10
                        anchors.verticalCenter: parent.verticalCenter
                        text: main.messageText
                        color: main.messageError ? theme.danger : theme.windowText
                        font.pixelSize: 12
                    }
                    OverlayButton {
                        objectName: "undoButton"
                        visible: main.api && main.api.undoAvailable
                        anchors.right: parent.right
                        anchors.rightMargin: 4
                        anchors.verticalCenter: parent.verticalCenter
                        variant: "quiet"
                        fontSize: 11
                        text: "Undo"
                        onClicked: main.api.undo()
                    }
                }

                Rectangle {
                    visible: main.lastError.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible ? 30 : 0
                    radius: 7
                    color: theme.base
                    Label {
                        objectName: "errorText"
                        anchors.left: parent.left
                        anchors.leftMargin: 10
                        anchors.verticalCenter: parent.verticalCenter
                        text: main.lastError
                        color: theme.danger
                        font.pixelSize: 12
                        elide: Text.ElideRight
                        width: parent.width - 20
                    }
                }

                WelcomePanel {
                    id: welcome
                    visible: main.status.known && !main.status.vault
                    objectName: "welcome"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                }

                UnlockPanel {
                    id: unlock
                    visible: main.status.known && main.status.vault && !main.status.unlocked
                    objectName: "mainUnlock"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                }

                Item {
                    visible: main.status.known && main.status.vault && main.status.unlocked
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    PasswordsView {
                        anchors.fill: parent
                        visible: main.section === "passwords"
                        objectName: "passwordsView"
                    }

                    DevicesView {
                        anchors.fill: parent
                        visible: main.section === "devices"
                        objectName: "devicesView"
                    }

                    HealthView {
                        anchors.fill: parent
                        visible: main.section === "health"
                        objectName: "healthView"
                    }

                    Item {
                        anchors.fill: parent
                        visible: main.section === "activity"
                        Activity {
                            anchors.fill: parent
                            objectName: "mainActivity"
                            busy: false
                            onCloseRequested: main.selectSection("passwords")
                            onUndoPreviewRequested: id => main.api.undoPreview(id)
                            onUndoImportRequested: id => main.api.undoImport(id)
                        }
                    }

                    Item {
                        anchors.fill: parent
                        visible: main.section === "importExport"
                        ImportExport {
                            anchors.fill: parent
                            objectName: "mainImportExport"
                            busy: false
                            onCloseRequested: main.selectSection("passwords")
                            onNotify: message => main.showMessage(message, false)
                            onPreviewRequested: (path, password, keyFile) => main.api.previewImport(path, password, keyFile)
                            onImportRequested: (path, password, keyFile, placement, group) => main.api.importFile(path, password, keyFile, placement, group)
                            onExportPreviewRequested: (format, password) => main.api.exportPreview(format, password)
                            onExportRequested: (format, password, path) => main.api.exportFile(format, password, path)
                        }
                    }

                    TrashView {
                        anchors.fill: parent
                        visible: main.section === "trash"
                        objectName: "trashView"
                    }

                    SettingsView {
                        anchors.fill: parent
                        visible: main.section === "settings"
                        objectName: "settingsView"
                    }
                }
            }

            ChooseEntriesDialog {
                id: chooseDialog
                anchors.fill: parent
                visible: main.chooseEntriesOpen
                objectName: "chooseEntriesDialog"
            }

            AddDeviceDialog {
                id: addDeviceDialog
                anchors.fill: parent
                visible: main.addDeviceOpen
                objectName: "addDeviceDialog"
            }
        }
    }

    component LabeledField: ColumnLayout {
        id: labeledRoot
        property string label: ""
        property alias text: field.text
        property alias field: field
        property bool secret: false
        property bool echo: false
        signal edited(string text)
        Layout.fillWidth: true
        spacing: 4
        Label {
            text: parent.label
            color: theme.placeholderText
            font.pixelSize: 11
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            radius: 7
            color: theme.base
            border.width: 1
            border.color: field.activeFocus ? theme.highlight : theme.mid
            TextInput {
                id: field
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                color: theme.windowText
                selectionColor: theme.highlight
                selectedTextColor: theme.highlightedText
                font.pixelSize: 13
                echoMode: parent.parent.secret && !parent.parent.echo ? TextInput.Password : TextInput.Normal
                clip: true
                onTextEdited: labeledRoot.edited(text)
            }
        }
    }

    component WelcomePanel: Item {
        id: welcomeRoot
        function goto(mode) { main.welcomeMode = mode; main.wizardError = "" }
        function submitCreate() { main.api.initVault(createPassword.field.text, createRepeat.field.text, createName.field.text) }
        function submitJoin() { main.api.joinVault(joinLink.field.text, joinPassword.field.text, joinName.field.text) }
        function submitRestore() { main.api.restoreVault(main.restoreData, restorePassword.field.text, restoreRepeat.field.text, restoreName.field.text) }
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(460, parent.width)
            spacing: 14
            visible: main.welcomeMode === "choices"
            Label {
                text: qsTr("Welcome to Tessera")
                color: theme.windowText
                font.pixelSize: 22
                font.weight: Font.DemiBold
            }
            Label {
                text: qsTr("This computer has no vault yet. Choose how to start.")
                color: theme.placeholderText
                font.pixelSize: 13
            }
            OverlayButton {
                objectName: "welcomeCreateButton"
                variant: "primary"
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                text: qsTr("Create a new vault")
                onClicked: parent.parent.goto("create")
            }
            OverlayButton {
                objectName: "welcomeJoinButton"
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                text: qsTr("Join your vault from another device")
                onClicked: parent.parent.goto("join")
            }
            OverlayButton {
                objectName: "welcomeRestoreButton"
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                text: qsTr("Restore from a backup file")
                onClicked: parent.parent.goto("restore")
            }
        }
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(440, parent.width)
            spacing: 10
            visible: main.welcomeMode === "create"
            Label { text: qsTr("Create a new vault"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            LabeledField { id: createPassword; objectName: "createPassword"; label: qsTr("Master password (at least 8 characters)"); secret: true; echo: false }
            LabeledField { id: createRepeat; objectName: "createRepeat"; label: qsTr("Repeat the password"); secret: true }
            LabeledField { id: createName; objectName: "createName"; label: qsTr("Device name") }
            Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                OverlayButton { objectName: "createSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Creating…") : qsTr("Create vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitCreate() }
                OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
            }
        }
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(460, parent.width)
            spacing: 10
            visible: main.welcomeMode === "join"
            Label { text: qsTr("Join your vault from another device"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: theme.placeholderText
                font.pixelSize: 12
                text: qsTr("On your phone open Settings → Devices → Add device. On another computer open Devices → Add device. Copy the pairing link and paste it here.")
            }
            LabeledField { id: joinLink; objectName: "joinLink"; label: qsTr("Pairing link") }
            LabeledField { id: joinPassword; objectName: "joinPassword"; label: qsTr("Master password"); secret: true }
            LabeledField { id: joinName; objectName: "joinName"; label: qsTr("Device name") }
            Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                OverlayButton { objectName: "joinSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Joining…") : qsTr("Join the vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitJoin() }
                OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
            }
        }
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(440, parent.width)
            spacing: 10
            visible: main.welcomeMode === "restore"
            Label { text: qsTr("Restore from a backup file"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            RowLayout {
                spacing: 8
                Label { Layout.fillWidth: true; text: main.restoreFileName.length > 0 ? main.restoreFileName : qsTr("No file chosen"); color: theme.placeholderText; font.pixelSize: 12; elide: Text.ElideMiddle }
                OverlayButton {
                    objectName: "restoreChoose"
                    text: qsTr("Choose file…")
                    onClicked: restoreDialog.open()
                }
            }
            FileDialog {
                id: restoreDialog
                title: qsTr("Choose a Tessera backup")
                fileMode: FileDialog.OpenFile
                nameFilters: ["Tessera backup (*.tessera)", "All files (*)"]
                onAccepted: main.loadBackupFile(selectedFile)
            }
            LabeledField { id: restorePassword; objectName: "restorePassword"; label: qsTr("Backup password"); secret: true }
            LabeledField { id: restoreRepeat; objectName: "restoreRepeat"; label: qsTr("Repeat the password"); secret: true }
            LabeledField { id: restoreName; objectName: "restoreName"; label: qsTr("Device name") }
            Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                OverlayButton { objectName: "restoreSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Restoring…") : qsTr("Restore the vault"); enabled: !main.wizardBusy && main.restoreData.length > 0; onClicked: welcomeRoot.submitRestore() }
                OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
            }
        }
    }

    component UnlockPanel: Item {
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(360, parent.width)
            spacing: 10
            Label { text: qsTr("Unlock Tessera"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            LabeledField { id: mainUnlockPassword; objectName: "mainUnlockPassword"; label: qsTr("Master password"); secret: true; function submit() { main.api.unlock(mainUnlockPassword.text) } }
            OverlayButton {
                objectName: "mainUnlockButton"
                variant: "primary"
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                text: qsTr("Unlock")
                enabled: mainUnlockPassword.text.length > 0
                onClicked: main.api.unlock(mainUnlockPassword.text)
            }
        }
    }

    function showUnlockPanel() {
        section = section
        sideUnlockPanel = true
    }
    property bool sideUnlockPanel: false

    component PasswordsView: Item {
        RowLayout {
            anchors.fill: parent
            spacing: 12

            ColumnLayout {
                Layout.minimumWidth: 280
                Layout.preferredWidth: 360
                Layout.maximumWidth: 380
                Layout.fillHeight: true
                spacing: 8

                Rectangle {
                    id: setupCard
                    visible: !main.settings.setupDone && main.settings.shortcutManaged === false || (!main.settings.setupDone)
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible ? setupColumn.implicitHeight + 20 : 0
                    radius: 8
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    ColumnLayout {
                        id: setupColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 6
                        Label { text: qsTr("Finish setting up"); color: theme.windowText; font.pixelSize: 12; font.weight: Font.DemiBold }
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Open Tessera with %1 from anywhere.").arg(main.settings.shortcut || "Super+P"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 6
                            OverlayButton { objectName: "setupUseShortcut"; variant: "quiet"; fontSize: 11; text: qsTr("Use %1").arg(main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : "Super+P"); onClicked: main.api.setShortcut(main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : "Super+P") }
                            OverlayButton { objectName: "setupAutostart"; variant: main.settings.autostart ? "primary" : "normal"; fontSize: 11; text: qsTr("Start at login"); onClicked: main.api.setAutostart(!main.settings.autostart) }
                            OverlayButton { objectName: "setupDismiss"; variant: "quiet"; fontSize: 11; text: qsTr("Dismiss"); onClicked: main.api.dismissSetup() }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 34
                    radius: 7
                    color: theme.base
                    border.width: 1
                    border.color: searchField.activeFocus ? theme.highlight : theme.mid
                    TextInput {
                        id: searchField
                        objectName: "mainSearch"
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
                        onTextChanged: main.searchText = text
                        Keys.onEscapePressed: text = ""
                        Keys.onDownPressed: entryList.incrementCurrentIndex()
                        Keys.onUpPressed: entryList.decrementCurrentIndex()
                    }
                    Label {
                        anchors.right: parent.right
                        anchors.rightMargin: 10
                        anchors.verticalCenter: parent.verticalCenter
                        visible: searchField.text.length === 0
                        text: qsTr("Search")
                        color: theme.faint
                        font.pixelSize: 13
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    ChipStrip {
                        id: groupStrip
                        objectName: "mainGroupStrip"
                        prefix: "maingroup"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 28
                        model: Groups.buildGroups(main.entries, main.groupPaths, main.ungrouped).chips
                        current: main.currentGroup
                        background: theme.window
                        onPicked: name => { main.currentGroup = name; entryList.currentIndex = -1 }
                        onDropped: name => { main.currentGroup = name; main.moveSelectedTo(name === main.ungrouped ? "" : name) }
                    }
                    OverlayButton {
                        objectName: "mainNewEntryButton"
                        variant: "quiet"
                        text: "+"
                        fontSize: 18
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        onClicked: main.startNew(main.currentGroup)
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("New entry (Ctrl+N)")
                    }
                    OverlayButton {
                        objectName: "groupMenuButton"
                        variant: "quiet"
                        text: "⋯"
                        fontSize: 14
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: main.currentGroup.length > 0
                        onClicked: groupMenu.popup()
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("Group menu")
                    }
                }

                Menu {
                    id: groupMenu
                    objectName: "groupMenu"
                    MenuItem { objectName: "groupNewEntry"; text: qsTr("New entry here"); onTriggered: main.startNew(main.currentGroup) }
                    MenuItem { objectName: "groupChooseEntries"; text: qsTr("Choose entries…"); onTriggered: main.chooseEntriesFor(main.currentGroup) }
                    MenuItem { objectName: "groupRename"; text: qsTr("Rename"); onTriggered: main.renameGroupFromMenu(main.currentGroup) }
                    MenuSeparator {}
                    MenuItem { objectName: "groupMoveUp"; text: qsTr("Move up"); enabled: main.groupList().indexOf(main.currentGroup) > 0; onTriggered: main.api.moveGroup(main.currentGroup, main.groupList().indexOf(main.currentGroup) - 1) }
                    MenuItem { objectName: "groupMoveDown"; text: qsTr("Move down"); enabled: main.groupList().indexOf(main.currentGroup) >= 0 && main.groupList().indexOf(main.currentGroup) < main.groupList().length - 1; onTriggered: main.api.moveGroup(main.currentGroup, main.groupList().indexOf(main.currentGroup) + 1) }
                    MenuSeparator {}
                    MenuItem { objectName: "groupDelete"; text: qsTr("Delete group"); enabled: main.currentGroup.length > 0 && main.groupList().indexOf(main.currentGroup) >= 0; onTriggered: main.deleteGroupFromMenu(main.currentGroup) }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    TextInput {
                        id: groupNameInput
                        objectName: "groupNameInput"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 28
                        color: theme.windowText
                        selectionColor: theme.highlight
                        selectedTextColor: theme.highlightedText
                        font.pixelSize: 12
                        visible: main.currentGroup === main.ungrouped || main.currentGroup === ""
                        clip: true
                        Keys.onReturnPressed: { main.api.createGroup(text.trim()); text = "" }
                        Keys.onEnterPressed: { main.api.createGroup(text.trim()); text = "" }
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: main.currentGroup !== "" && main.currentGroup !== main.ungrouped
                        text: main.currentGroup
                        color: theme.windowText
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                }

                ListView {
                    id: entryList
                    objectName: "mainEntryList"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 2
                    model: main.filtered()
                    currentIndex: -1
                    boundsBehavior: Flickable.StopAtBounds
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
                        objectName: "entryRow:" + modelData.title
                        width: entryList.width
                        height: 50
                        radius: 7
                        color: selected ? theme.selection : (rowMouse.containsMouse ? theme.midlight : "transparent")
                        border.width: main.selectedPath === modelData.path && main.selectedPaths.length === 0 ? 1 : 0
                        border.color: theme.highlight

                        EntryIcon {
                            id: rowIcon
                            anchors.left: parent.left
                            anchors.leftMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            title: maskRow.modelData.title
                            source: maskRow.modelData.icon || ""
                            size: 28
                        }
                        Column {
                            anchors.left: rowIcon.right
                            anchors.leftMargin: 10
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 1
                            Label {
                                text: maskRow.modelData.title
                                color: theme.windowText
                                font.pixelSize: 13
                                elide: Text.ElideRight
                                width: parent.width
                            }
                            Label {
                                text: maskRow.modelData.ending || maskRow.modelData.username || maskRow.modelData.group || ""
                                color: theme.placeholderText
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                width: parent.width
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
                                if (event.modifiers & Qt.ControlModifier) {
                                    const next = main.selectedPaths.slice()
                                    const at = next.indexOf(maskRow.modelData.path)
                                    if (at >= 0) {
                                        next.splice(at, 1)
                                    } else {
                                        next.push(maskRow.modelData.path)
                                    }
                                    main.selectedPaths = next
                                } else if (event.modifiers & Qt.ShiftModifier && main.selectedPath.length > 0) {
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
                                searchField.forceActiveFocus()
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
                        Menu {
                            id: entryMenu
                            objectName: "entryMenu"
                            MenuItem { objectName: "entryEdit"; visible: main.selectedPaths.length <= 1; text: qsTr("Edit"); onTriggered: main.startEdit() }
                            Menu { id: moveMenu; objectName: "moveToMenu"; title: qsTr("Move to group");
                                Repeater {
                                    model: main.groupList()
                                    delegate: MenuItem { required property var modelData; required property int index; text: modelData; onTriggered: main.moveSelectedTo(modelData) }
                                }
                                MenuSeparator {}
                                MenuItem { text: qsTr("New group…"); onTriggered: main.createGroupFromMenu() }
                                MenuItem { text: qsTr("General"); onTriggered: main.moveSelectedTo("") }
                            }
                            MenuItem { objectName: "entryTrash"; text: qsTr("Move to trash"); onTriggered: main.deleteSelected() }
                        }
                    }
                }

                RowLayout {
                    visible: main.filtered().length === 0 && main.entries.length > 0
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: main.currentGroup.length > 0 ? qsTr("Nothing here yet") : qsTr("No matches")
                        color: theme.placeholderText
                        font.pixelSize: 13
                    }
                    OverlayButton {
                        objectName: "emptyChooseEntries"
                        visible: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped
                        text: qsTr("Choose entries…")
                        onClicked: main.chooseEntriesFor(main.currentGroup)
                    }
                }
            }

            Rectangle {
                objectName: "detailsPane"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumWidth: 320
                clip: true
                radius: 9
                color: theme.base
                border.width: 1
                border.color: theme.mid

                ColumnLayout {
                    id: detailsColumn
                    objectName: "detailsColumn"
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    visible: !main.editing && !main.creatingEntry

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        OverlayButton { objectName: "detailsTab"; variant: main.detailsTab === "details" ? "primary" : "quiet"; fontSize: 12; text: qsTr("Details"); enabled: main.selectedPath.length > 0; onClicked: main.detailsTab = "details" }
                        OverlayButton { objectName: "historyTab"; variant: main.detailsTab === "history" ? "primary" : "quiet"; fontSize: 12; text: qsTr("History"); enabled: main.selectedPath.length > 0; onClicked: main.openHistory() }
                        Label { Layout.fillWidth: true; text: main.selectedPath.length > 0 ? (main.detailsEntry.title || "") : ""; color: theme.placeholderText; font.pixelSize: 12; elide: Text.ElideRight }
                        OverlayButton { objectName: "detailsEditButton"; visible: main.selectedPath.length > 0 && main.detailsTab === "details"; text: qsTr("Edit"); onClicked: main.startEdit() }
                    }

                    EntryDetails {
                        visible: main.detailsTab === "details"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        maxFieldsHeight: 460
                        entry: main.detailsEntry
                        fields: main.detailsFields
                        totpCode: main.detailsTotp
                        totpPeriod: main.detailsEntry.totpPeriod || 30
                        ready: main.detailsFields.length > 0
                        fieldsLoaded: main.detailsFields.length > 0
                        cardFace: main.api.cardFace
                        onCopyRequested: function(value, message, validUntil, sensitive) { main.api.copyValue(value, message, validUntil, sensitive) }
                        onWebsiteOpenRequested: url => main.api.openUrl(url)
                        onOpenRequested: main.api.openUrl(main.detailsEntry.url || "")
                        onEditRequested: main.startEdit()
                        onDeleteRequested: function(path) { main.deleteSelected() }
                        onRefreshRequested: main.api.loadDetails(main.selectedPath, !!main.detailsEntry.hasTotp, true, main.detailsEntry.totpPeriod || 30)
                        onPasskeyExportRequested: (path, password, file) => main.api.exportPasskey(path, password, file)
                        onCloseRequested: main.selectedPath = ""
                    }

                    ListView {
                        id: historyList
                        objectName: "historyList"
                        visible: main.detailsTab === "history"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 4
                        model: main.historyVersions
                        delegate: Rectangle {
                            required property var modelData
                            width: historyList.width
                            height: 54
                            radius: 6
                            color: theme.window
                            Column {
                                anchors.left: parent.left
                                anchors.leftMargin: 10
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 2
                                Label { text: new Date(modelData.at).toLocaleString(); color: theme.windowText; font.pixelSize: 12 }
                                Label { text: modelData.fields.map(field => field.name).join(", "); color: theme.placeholderText; font.pixelSize: 11; elide: Text.ElideRight; width: 320 }
                            }
                            OverlayButton {
                                objectName: "restoreVersion:" + modelData.version.m
                                anchors.right: parent.right
                                anchors.rightMargin: 8
                                anchors.verticalCenter: parent.verticalCenter
                                fontSize: 11
                                text: qsTr("Restore this version")
                                onClicked: { restoreVersionConfirm.version = modelData.version; restoreVersionConfirm.open() }
                            }
                        }
                    }
                    Label {
                        visible: main.detailsTab === "history" && main.historyVersions.length === 0
                        Layout.fillWidth: true
                        text: qsTr("No older versions yet")
                        color: theme.placeholderText
                        font.pixelSize: 12
                    }
                    Label {
                        visible: main.detailsTab === "details" && main.selectedPath.length === 0
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        text: qsTr("Select an entry to see its details")
                        color: theme.placeholderText
                        font.pixelSize: 13
                    }
                }

                EntryForm {
                    id: editorForm
                    objectName: "mainEditor"
                    visible: main.editing || main.creatingEntry
                    anchors.fill: parent
                    anchors.margins: 12
                    typedValue: (name, text) => main.api.typedValue(name, text)
                    typedShown: (name, value) => main.api.typedShown(name, value)
                    sshKeys: main.api.sshKeys
                    groups: main.groupPaths.map(path => path.split("/").join(" / "))
                    maxCardsHeight: 500
                    onEdited: {}
                    onSaveRequested: function(request) { main.api.saveEntry(JSON.stringify(request)) }
                    onGenerateRequested: {}
                    onTotpCaptureRequested: main.api.captureEditorTotp()
                    onCancelRequested: main.cancelEditor()
                    onCloseRequested: main.cancelEditor()
                }
            }
        }
    }

    Dialog {
        id: restoreVersionConfirm
        property var version: null
        title: qsTr("Restore this version")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 360
        standardButtons: Dialog.Ok | Dialog.Cancel
        contentItem: Label {
            text: qsTr("Restore this version? The current values stay in the history.")
            color: theme.windowText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        onAccepted: main.restoreVersion(version)
    }

    Dialog {
        id: groupDialog
        visible: main.groupDialogOpen
        title: main.groupDialogTitle
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 320
        contentItem: ColumnLayout {
            spacing: 8
            LabeledField { id: groupDialogField; objectName: "groupDialogField"; label: qsTr("Group name"); text: main.groupDialogName; onEdited: text => main.groupDialogName = text }
        }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.submitGroupDialog()
    }

    component DevicesView: Item {
        ColumnLayout {
            anchors.fill: parent
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("Devices"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold; Layout.fillWidth: true }
                OverlayButton { objectName: "addDeviceButton"; variant: "primary"; text: qsTr("Add a device"); onClicked: main.openAddDevice() }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 9
                color: theme.base
                ListView {
                    id: devicesList
                    anchors.fill: parent
                    anchors.margins: 8
                    clip: true
                    spacing: 4
                    model: main.devices
                    delegate: Rectangle {
                        required property var modelData
                        objectName: "deviceRow:" + modelData.name
                        width: devicesList.width
                        height: 62
                        radius: 7
                        color: theme.window
                        Column {
                            anchors.left: parent.left
                            anchors.leftMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 2
                            Row {
                                spacing: 8
                                Label { text: modelData.name; color: theme.windowText; font.pixelSize: 13; font.weight: Font.DemiBold }
                                Label { visible: modelData.this; text: qsTr("This computer"); color: theme.highlight; font.pixelSize: 11 }
                                Label { visible: modelData.addresses && modelData.addresses.length > 0; text: qsTr("online now"); color: theme.windowText; font.pixelSize: 11 }
                            }
                            Label {
                                text: (modelData.kind === "mobile" ? qsTr("Phone") : qsTr("Computer")) + (modelData.seen ? " · " + qsTr("last seen %1").arg(main.timeAgo(modelData.seen)) : "")
                                color: theme.placeholderText
                                font.pixelSize: 11
                            }
                        }
                        Row {
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6
                            OverlayButton { objectName: "renameDevice:" + modelData.name; fontSize: 11; text: qsTr("Rename"); onClicked: main.startRenameDevice(modelData) }
                            OverlayButton { objectName: "removeDevice:" + modelData.name; visible: !modelData.this; fontSize: 11; variant: "danger"; text: qsTr("Remove"); onClicked: main.startRemoveDevice(modelData) }
                        }
                    }
                }
            }
            Label {
                visible: main.devices.length === 0
                text: qsTr("No devices yet")
                color: theme.placeholderText
                font.pixelSize: 12
            }
        }
    }

    Dialog {
        id: renameDeviceDialog
        visible: main.renameDeviceOpen
        title: qsTr("Rename device")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 340
        contentItem: LabeledField { label: qsTr("Device name"); text: main.dialogName; onEdited: text => main.dialogName = text }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.api.renameDevice(main.renameDeviceFingerprint, main.dialogName.trim())
        onClosed: main.renameDeviceOpen = false
    }

    Dialog {
        id: removeDeviceDialog
        visible: main.removeDeviceOpen
        title: qsTr("Remove this device?")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 420
        contentItem: ColumnLayout {
            spacing: 8
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("The device loses access to the vault and will not receive new changes.")
                color: theme.windowText
                font.pixelSize: 12
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("If the device was lost or stolen, change the master password afterwards.")
                color: theme.placeholderText
                font.pixelSize: 12
            }
            OverlayButton { objectName: "changePasswordLink"; variant: "quiet"; fontSize: 11; text: qsTr("Change master password"); onClicked: { main.removeDeviceOpen = false; main.selectSection("settings"); main.changePasswordOpen = true } }
        }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.api.removeDevice(main.removeDeviceFingerprint)
        onClosed: main.removeDeviceOpen = false
    }

    component AddDeviceDialog: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.55)
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 40)
            height: addColumn.implicitHeight + 36
            radius: 12
            color: theme.window
            border.width: 1
            border.color: theme.mid
            ColumnLayout {
                id: addColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 18
                spacing: 10
                Label { text: main.joiningResult.length > 0 ? main.joiningResult : qsTr("Add a device"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold }
                RowLayout {
                    visible: !main.listen.enabled
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Other devices can reach this computer only while it accepts connections.")
                        color: theme.placeholderText
                        font.pixelSize: 12
                    }
                    OverlayButton {
                        objectName: "addDeviceListenToggle"
                        enabled: !main.listen.managed
                        text: main.listen.managed ? qsTr("Set by your system configuration") : qsTr("Let other devices connect")
                        onClicked: main.api.setListen(true)
                    }
                }
                Label {
                    visible: main.listen.enabled && main.listen.managed
                    text: qsTr("Set by your system configuration")
                    color: theme.placeholderText
                    font.pixelSize: 11
                }
                LabeledField { id: addName; objectName: "addDeviceName"; label: qsTr("Device name (optional)"); visible: main.invite === null; Layout.fillWidth: true }
                OverlayButton {
                    objectName: "showCodeButton"
                    visible: main.invite === null && main.listen.enabled
                    variant: "primary"
                    text: qsTr("Show code")
                    onClicked: main.api.addDevice(addName.text)
                }
                Rectangle {
                    visible: main.invite !== null
                    Layout.alignment: Qt.AlignHCenter
                    width: qrCanvas.width + 24
                    height: qrCanvas.height + 24
                    radius: 10
                    color: "#ffffff"
                    Canvas {
                        id: qrCanvas
                        objectName: "addDeviceQr"
                        width: 260
                        height: 260
                        property var rows: main.invite !== null && main.api ? main.api.qrMatrix(main.invite.link) : ""
                        onRowsChanged: requestPaint()
                        onPaint: {
                            const context = getContext("2d")
                            context.fillStyle = "#ffffff"
                            context.fillRect(0, 0, width, height)
                            if (!rows) {
                                return
                            }
                            const lines = rows.split("\n")
                            const side = Math.max(lines.length, 1)
                            const cell = width / side
                            context.fillStyle = "#141619"
                            for (let y = 0; y < lines.length; ++y) {
                                for (let x = 0; x < lines[y].length; ++x) {
                                    if (lines[y][x] === "1") {
                                        context.fillRect(Math.floor(x * cell), Math.floor(y * cell), Math.ceil(cell), Math.ceil(cell))
                                    }
                                }
                            }
                        }
                    }
                }
                Rectangle {
                    visible: main.invite !== null
                    Layout.fillWidth: true
                    Layout.preferredHeight: 34
                    radius: 7
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    Label {
                        anchors.left: parent.left
                        anchors.leftMargin: 10
                        anchors.right: parent.right
                        anchors.rightMargin: 70
                        anchors.verticalCenter: parent.verticalCenter
                        text: main.invite !== null ? "tessera pair '" + main.invite.link + "'" : ""
                        color: theme.windowText
                        font.pixelSize: 11
                        font.family: "monospace"
                        elide: Text.ElideMiddle
                    }
                    OverlayButton {
                        objectName: "copyPairingCommand"
                        anchors.right: parent.right
                        anchors.rightMargin: 4
                        anchors.verticalCenter: parent.verticalCenter
                        fontSize: 11
                        text: qsTr("Copy")
                        onClicked: main.api.copyValue("tessera pair '" + main.invite.link + "'", qsTr("Copied"), Date.now() / 1000 + 15, true)
                    }
                }
                Label {
                    visible: main.invite !== null
                    objectName: "inviteCountdown"
                    text: qsTr("Expires in %1").arg(main.expiresText())
                    color: theme.placeholderText
                    font.pixelSize: 12
                }
                RowLayout {
                    spacing: 8
                    OverlayButton { objectName: "cancelAddDevice"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
                }
            }
        }
    }

    function expiresText() {
        if (!invite || !invite.expires) {
            return "0:00"
        }
        const left = Math.max(0, Math.floor((invite.expires - Date.now()) / 1000))
        const minutes = Math.floor(left / 60)
        const seconds = left % 60
        return minutes + ":" + (seconds < 10 ? "0" : "") + seconds
    }

    component TrashView: Item {
        ColumnLayout {
            anchors.fill: parent
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("Trash"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold; Layout.fillWidth: true }
                OverlayButton { objectName: "emptyTrashButton"; visible: main.trash.length > 0; variant: "danger"; text: qsTr("Empty trash"); onClicked: { main.emptyTrashOpen = true; emptyTrashDialog.open() } }
            }
            ListView {
                id: trashList
                objectName: "trashList"
                visible: main.trash.length > 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 4
                model: main.trash
                delegate: Rectangle {
                    required property var modelData
                    objectName: "trashRow:" + modelData.title
                    width: trashList.width
                    height: 54
                    radius: 7
                    color: theme.base
                    Column {
                        anchors.left: parent.left
                        anchors.leftMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 2
                        Label { text: modelData.title; color: theme.windowText; font.pixelSize: 13 }
                        Label { text: qsTr("Deleted %1 · removed in %2 days").arg(main.timeAgo(modelData.trashed)).arg(main.trashDaysLeft(modelData.trashed)); color: theme.placeholderText; font.pixelSize: 11 }
                    }
                    Row {
                        anchors.right: parent.right
                        anchors.rightMargin: 8
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 6
                        OverlayButton { objectName: "restoreTrash:" + modelData.title; fontSize: 11; text: qsTr("Restore"); onClicked: main.restoreTrash(modelData.path) }
                        OverlayButton { objectName: "purgeTrash:" + modelData.title; fontSize: 11; variant: "danger"; text: qsTr("Delete forever"); onClicked: { main.purgePath = modelData.path; purgeDialog.open() } }
                    }
                }
            }
            Label {
                visible: main.trash.length === 0
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 40
                text: qsTr("The trash is empty")
                color: theme.placeholderText
                font.pixelSize: 13
            }
        }
    }

    Dialog {
        id: emptyTrashDialog
        visible: main.emptyTrashOpen
        title: qsTr("Empty the trash?")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 360
        contentItem: Label { text: qsTr("Everything in the trash is deleted forever."); color: theme.windowText; font.pixelSize: 12; wrapMode: Text.WordWrap }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.api.emptyTrash(JSON.stringify(main.trash.map(entry => entry.path)))
        onClosed: main.emptyTrashOpen = false
    }

    Dialog {
        id: purgeDialog
        visible: main.purgePath.length > 0
        title: qsTr("Delete forever?")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 360
        contentItem: Label { text: qsTr("This entry cannot be restored."); color: theme.windowText; font.pixelSize: 12; wrapMode: Text.WordWrap }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.api.purgeEntry(main.purgePath)
        onClosed: main.purgePath = ""
    }

    component HealthView: Item {
        ColumnLayout {
            anchors.fill: parent
            spacing: 10
            Label { text: qsTr("Password health"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold }
            Label {
                visible: main.health.reused.length === 0 && main.health.weak.length === 0
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 30
                text: qsTr("All your passwords look good")
                color: theme.placeholderText
                font.pixelSize: 13
            }
            Flickable {
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: healthColumn.implicitHeight
                clip: true
                ColumnLayout {
                    id: healthColumn
                    width: parent.width
                    spacing: 8
                    Label { visible: main.health.reused.length > 0; text: qsTr("Reused passwords"); color: theme.windowText; font.pixelSize: 13; font.weight: Font.DemiBold }
                    Repeater {
                        model: main.health.reused
                        delegate: Rectangle {
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.preferredHeight: 40
                            radius: 7
                            color: theme.base
                            Row {
                                anchors.left: parent.left
                                anchors.leftMargin: 10
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 8
                                Repeater {
                                    model: modelData
                                    delegate: OverlayButton {
                                        required property var modelData
                                        objectName: "healthReused:" + modelData.id
                                        fontSize: 11
                                        variant: "quiet"
                                        text: modelData.title
                                        onClicked: main.openEntryById(modelData.id)
                                    }
                                }
                            }
                        }
                    }
                    Label { visible: main.health.weak.length > 0; text: qsTr("Weak passwords"); color: theme.windowText; font.pixelSize: 13; font.weight: Font.DemiBold }
                    Repeater {
                        model: main.health.weak
                        delegate: Rectangle {
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.preferredHeight: 40
                            radius: 7
                            color: theme.base
                            Row {
                                anchors.left: parent.left
                                anchors.leftMargin: 10
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 8
                                OverlayButton { objectName: "healthEntry:" + modelData.id; fontSize: 11; variant: "quiet"; text: modelData.title; onClicked: main.openEntryById(modelData.id) }
                                Label { anchors.verticalCenter: parent.verticalCenter; text: qsTr("score %1 of 4").arg(modelData.score); color: theme.warning; font.pixelSize: 11 }
                            }
                        }
                    }
                }
            }
        }
    }

    component SettingsView: Item {
        ScrollView {
            id: settingsScroll
            objectName: "settingsScroll"
            anchors.fill: parent
            clip: true
            ColumnLayout {
                width: parent.width - 20
                spacing: 14

                Label { text: qsTr("General"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: generalColumn.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    ColumnLayout {
                        id: generalColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label { text: qsTr("Open Tessera with"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 6
                            Label {
                                objectName: "shortcutValue"
                                Layout.fillWidth: true
                                text: main.recordingShortcut ? (main.recordedShortcut.length > 0 ? main.recordedShortcut : qsTr("Press the keys, Enter to keep, Esc to cancel")) : (main.settings.shortcutManaged ? qsTr("Set by your system configuration") : (main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : qsTr("No shortcut")))
                                color: main.recordingShortcut ? theme.highlight : (main.settings.shortcutManaged ? theme.warning : theme.windowText)
                                font.pixelSize: 13
                                focus: main.recordingShortcut
                                Keys.onPressed: function(event) {
                                    if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                        if (main.recordedShortcut.length > 0) {
                                            main.api.setShortcut(main.recordedShortcut)
                                        }
                                        main.recordingShortcut = false
                                        event.accepted = true
                                    } else if (event.key === Qt.Key_Escape) {
                                        main.recordingShortcut = false
                                        event.accepted = true
                                    } else {
                                        main.recordShortcutKey(event)
                                        event.accepted = true
                                    }
                                }
                            }
                            OverlayButton {
                                objectName: "shortcutChange"
                                visible: !main.recordingShortcut && !main.settings.shortcutManaged
                                text: qsTr("Change")
                                onClicked: { main.recordedShortcut = ""; main.recordingShortcut = true; Qt.callLater(() => shortcutRecorder.forceActiveFocus()) }
                            }
                            OverlayButton {
                                objectName: "shortcutRemove"
                                visible: !main.recordingShortcut && !main.settings.shortcutManaged && main.settings.shortcut.length > 0
                                variant: "quiet"
                                text: qsTr("Remove")
                                onClicked: main.api.setShortcut("")
                            }
                            OverlayButton {
                                objectName: "shortcutConfigure"
                                visible: !main.recordingShortcut && !main.settings.shortcutManaged && main.settings.shortcutBackend === "portal" && main.settings.shortcut.length > 0
                                text: qsTr("Desktop shortcut settings")
                                onClicked: main.api.configureShortcut()
                            }
                        }
                        Item {
                            id: shortcutRecorder
                            objectName: "shortcutRecorder"
                            visible: main.recordingShortcut
                            focus: main.recordingShortcut
                            Layout.preferredWidth: 1
                            Layout.preferredHeight: 1
                            Keys.onPressed: function(event) { settingsShortcutKeys(event) }
                        }
                        RowLayout {
                            visible: !main.settings.shortcutManaged && main.settings.shortcutBackend !== "portal" && main.settings.shortcut.length > 0
                            Layout.fillWidth: true
                            spacing: 6
                            Label { Layout.fillWidth: true; text: qsTr("No global shortcut service here. Bind a key to this command in your desktop settings:"); color: theme.placeholderText; font.pixelSize: 11; wrapMode: Text.WordWrap }
                            Label { objectName: "shortcutCommand"; text: "tessera-desktop"; color: theme.windowText; font.pixelSize: 11; font.family: "monospace" }
                            OverlayButton { objectName: "copyShortcutCommand"; fontSize: 11; text: qsTr("Copy"); onClicked: main.copy("tessera-desktop", qsTr("Command copied")) }
                        }
                    }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: generalRow.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    RowLayout {
                        id: generalRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label { Layout.fillWidth: true; text: main.settings.autostartManaged ? qsTr("Start at login: set by your system configuration") : qsTr("Start at login"); color: theme.windowText; font.pixelSize: 13 }
                        OverlayButton { objectName: "autostartToggle"; enabled: !main.settings.autostartManaged; variant: main.settings.autostart ? "primary" : "normal"; text: main.settings.autostart ? qsTr("On") : qsTr("Off"); onClicked: main.api.setAutostart(!main.settings.autostart) }
                    }
                }
                Rectangle {
                    visible: main.api && main.api.trayAvailable()
                    Layout.fillWidth: true
                    Layout.preferredHeight: trayRow.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    RowLayout {
                        id: trayRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label { Layout.fillWidth: true; text: qsTr("Show icon in the tray"); color: theme.windowText; font.pixelSize: 13 }
                        OverlayButton { objectName: "trayIconToggle"; variant: main.settings.trayIcon ? "primary" : "normal"; text: main.settings.trayIcon ? qsTr("On") : qsTr("Off"); onClicked: main.api.setTrayIcon(!main.settings.trayIcon) }
                    }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: languageColumn.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    ColumnLayout {
                        id: languageColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 6
                        Label { text: qsTr("Language"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 4
                            Repeater {
                                model: main.languages
                                delegate: OverlayButton {
                                    required property var modelData
                                    objectName: "language:" + modelData[0]
                                    fontSize: 10
                                    variant: main.settings.language === modelData[0] ? "primary" : "normal"
                                    text: modelData[1]
                                    onClicked: main.api.setLanguage(modelData[0])
                                }
                            }
                        }
                    }
                }
                OverlayButton { objectName: "settingsQuit"; variant: "danger"; text: qsTr("Quit Tessera"); onClicked: main.api.quitApp() }

                Label { text: qsTr("Security"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: securityColumn.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    ColumnLayout {
                        id: securityColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label { text: qsTr("Lock after"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 4
                            Repeater {
                                model: main.lockChoices
                                delegate: OverlayButton {
                                    required property var modelData
                                    objectName: "lockAfter:" + modelData[0]
                                    fontSize: 11
                                    variant: main.settings.lockAfter === modelData[0] ? "primary" : "normal"
                                    text: modelData[1]
                                    onClicked: main.api.setLockAfter(modelData[0])
                                }
                            }
                        }
                        RowLayout {
                            spacing: 8
                            Label { Layout.fillWidth: true; text: qsTr("Lock when the screen locks or the computer sleeps"); color: theme.windowText; font.pixelSize: 13 }
                            OverlayButton { objectName: "lockOnScreenLockToggle"; variant: main.settings.lockOnScreenLock ? "primary" : "normal"; text: main.settings.lockOnScreenLock ? qsTr("On") : qsTr("Off"); onClicked: main.api.setLockOnScreenLock(!main.settings.lockOnScreenLock) }
                        }
                        Label { text: qsTr("Clear copied passwords after"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 4
                            Repeater {
                                model: main.clipboardChoices
                                delegate: OverlayButton {
                                    required property var modelData
                                    objectName: "clipboard:" + modelData[0]
                                    fontSize: 11
                                    variant: main.settings.clipboardSeconds === modelData[0] ? "primary" : "normal"
                                    text: modelData[1]
                                    onClicked: main.api.setClipboardSeconds(modelData[0])
                                }
                            }
                        }
                        RowLayout {
                            spacing: 8
                            OverlayButton { objectName: "changePasswordButton"; text: qsTr("Change master password"); onClicked: { main.changePasswordOpen = true; changePasswordDialog.open() } }
                            OverlayButton { objectName: "lockNowButton"; text: qsTr("Lock now"); onClicked: main.api.lock() }
                        }
                    }
                }

                Label { text: qsTr("Sync and devices"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: syncColumn.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    ColumnLayout {
                        id: syncColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label {
                            objectName: "syncStatusLine"
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            text: main.statusSummary()
                            color: main.status.syncError ? theme.danger : theme.placeholderText
                            font.pixelSize: 12
                        }
                        RowLayout {
                            spacing: 8
                            OverlayButton { objectName: "settingsSyncNow"; enabled: !main.status.syncing; text: main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now"); onClicked: main.api.syncNow() }
                            OverlayButton { objectName: "settingsDevicesLink"; variant: "quiet"; text: qsTr("Open Devices"); onClicked: main.selectSection("devices") }
                        }
                        RowLayout {
                            spacing: 8
                            Label { Layout.fillWidth: true; text: main.listen.managed ? qsTr("Let other devices connect to this computer: set by your system configuration") : qsTr("Let other devices connect to this computer"); color: theme.windowText; font.pixelSize: 13; wrapMode: Text.Wrap }
                            OverlayButton { objectName: "listenToggle"; enabled: !main.listen.managed; variant: main.listen.enabled ? "primary" : "normal"; text: main.listen.enabled ? qsTr("On") : qsTr("Off"); onClicked: main.api.setListen(!main.listen.enabled) }
                        }
                        Label { visible: main.listen.enabled && main.listen.address.length > 0; text: qsTr("Reachable at %1").arg(main.listen.address); color: theme.placeholderText; font.pixelSize: 11 }
                    }
                }

                Label { text: qsTr("Passwords"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: passwordsColumn.implicitHeight + 20
                    radius: 8
                    color: theme.base
                    ColumnLayout {
                        id: passwordsColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 8
                        Label { text: qsTr("Generator style"); color: theme.placeholderText; font.pixelSize: 11 }
                        RowLayout {
                            spacing: 4
                            Repeater {
                                model: main.generatorStyles
                                delegate: OverlayButton {
                                    required property var modelData
                                    objectName: "generatorStyle:" + modelData[0]
                                    fontSize: 11
                                    variant: main.settings.generatorStyle === modelData[0] ? "primary" : "normal"
                                    text: modelData[1]
                                    onClicked: main.api.setGenerator(modelData[0], main.settings.generatorLength)
                                }
                            }
                        }
                        RowLayout {
                            spacing: 8
                            Label { text: qsTr("Length"); color: theme.placeholderText; font.pixelSize: 11 }
                            Repeater {
                                model: main.generatorLengthOptions()
                                delegate: OverlayButton {
                                    required property var modelData
                                    fontSize: 11
                                    variant: main.settings.generatorLength === modelData ? "primary" : "normal"
                                    text: String(modelData)
                                    onClicked: main.api.setGenerator(main.settings.generatorStyle, modelData)
                                }
                            }
                        }
                        RowLayout {
                            spacing: 8
                            Label { Layout.fillWidth: true; text: qsTr("Website icons"); color: theme.windowText; font.pixelSize: 13 }
                            OverlayButton { objectName: "websiteIconsToggle"; variant: main.settings.websiteIcons ? "primary" : "normal"; text: main.settings.websiteIcons ? qsTr("On") : qsTr("Off"); onClicked: main.api.setWebsiteIcons(!main.settings.websiteIcons) }
                        }
                    }
                }

                Label { text: qsTr("Backup"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                RowLayout {
                    spacing: 8
                    OverlayButton { objectName: "backupOpen"; text: qsTr("Export or import a backup…"); onClicked: main.selectSection("importExport") }
                }
                Item { Layout.preferredHeight: 12 }
            }
        }
    }

    function generatorLengthOptions() {
        const info = generatorLengths[settings.generatorStyle]
        if (!info) {
            return []
        }
        const options = []
        const from = info.from
        const to = Math.min(info.to, from + 12)
        for (let value = from; value <= to; ++value) {
            options.push(value)
            if (options.length >= 5) {
                break
            }
        }
        if (options.indexOf(info.initial) < 0) {
            options.push(info.initial)
        }
        return options
    }

    function settingsShortcutKeys(event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (recordedShortcut.length > 0) {
                api.setShortcut(recordedShortcut)
            }
            recordingShortcut = false
        } else if (event.key === Qt.Key_Escape) {
            recordingShortcut = false
        } else {
            recordShortcutKey(event)
        }
        event.accepted = true
    }

    function statusLine() {
        if (!status.known) {
            return ""
        }
        if (!status.vault) {
            return qsTr("No vault on this computer")
        }
        if (!status.unlocked) {
            return qsTr("Locked")
        }
        if (status.syncError && status.syncError.length > 0) {
            return qsTr("Sync failed - %1").arg(status.syncError)
        }
        if (status.recovery) {
            return qsTr("Recovery needed")
        }
        if (status.lastSync) {
            return qsTr("Unlocked · synced %1").arg(Groups.ago(Math.max(0, Math.floor(((status.now || Date.now()) - status.lastSync) / 1000))))
        }
        return qsTr("Unlocked · not synced yet")
    }

    function statusSummary() {
        if (status.syncing) {
            return qsTr("Syncing…")
        }
        if (status.syncError && status.syncError.length > 0) {
            return qsTr("Last sync failed - %1").arg(status.syncError)
        }
        if (status.lastSync) {
            return qsTr("Last synced %1").arg(Groups.ago(Math.max(0, Math.floor(((status.now || Date.now()) - status.lastSync) / 1000))))
        }
        return qsTr("Not synced yet")
    }

    component ChooseEntriesDialog: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.55)
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(620, parent.width - 40)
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

    function chooseRows(query) {
        const order = chooseOrder()
        let inside = order.inside
        let others = order.others
        if (query && query.trim().length > 0) {
            const rank = (candidates) => api.searchEntries(JSON.stringify(candidates), query)
            const insideRank = rank(inside)
            inside = insideRank.map(index => inside[index]).filter(Boolean)
            const othersRank = rank(others)
            others = othersRank.map(index => others[index]).filter(Boolean)
        }
        const rows = [{ "heading": qsTr("In this group"), "path": "", "title": "" }]
        if (inside.length === 0) {
            rows.push({ "heading": qsTr("No entries in this group yet"), "path": "", "title": "" })
        }
        for (const entry of inside) {
            rows.push(Object.assign({ "heading": "" }, entry))
        }
        rows.push({ "heading": qsTr("Other entries"), "path": "", "title": "" })
        for (const entry of others) {
            rows.push(Object.assign({ "heading": "" }, entry))
        }
        return rows
    }

    function chooseText() {
        const delta = chooseDelta()
        return (delta.added > 0 ? "+" + delta.added : "") + (delta.removed > 0 ? (delta.added > 0 ? " " : "") + "−" + delta.removed : "")
    }

    function chooseSaveLabel() {
        const delta = chooseDelta()
        return qsTr("Save · +%1 −%2").arg(delta.added).arg(delta.removed)
    }

    Dialog {
        id: changePasswordDialog
        visible: main.changePasswordOpen
        title: qsTr("Change master password")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 380
        contentItem: ColumnLayout {
            spacing: 8
            LabeledField { id: changeCurrent; objectName: "changeCurrent"; label: qsTr("Current password"); secret: true }
            LabeledField { id: changeNew; objectName: "changeNew"; label: qsTr("New password (at least 8 characters)"); secret: true }
            LabeledField { id: changeRepeat; objectName: "changeRepeat"; label: qsTr("Repeat the new password"); secret: true }
        }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text)
        onClosed: { main.changePasswordOpen = false; changeCurrent.text = ""; changeNew.text = ""; changeRepeat.text = "" }
    }

    function loadBackupFile(url) {
        const path = String(url).replace(/^file:\/\//, "")
        const request = new XMLHttpRequest()
        request.open("GET", url, false)
        try {
            request.send()
            if (request.status === 0 || request.status === 200) {
                restoreData = Qt.btoa(request.responseText)
                restoreFileName = path.split("/").pop()
                wizardError = ""
            }
        } catch (error) {
            wizardError = qsTr("The file could not be read.")
        }
    }
}
