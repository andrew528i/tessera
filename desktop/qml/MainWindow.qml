import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQuick.Window
import "Groups.js" as Groups
import "Theme.js" as ThemeJs

Window {
    id: main
    objectName: "mainWindow"
    width: 980
    height: 660
    minimumWidth: 720
    minimumHeight: 480
    visible: api ? api.mainVisible : false
    title: qsTr("Tessera")
    color: theme.window
    property var api: null
    property string section: "passwords"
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
    property var detailsAttachments: []
    property bool detailsLoading: false
    property bool detailsLoaded: false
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
    property double inviteNow: 0
    property double inviteShownAt: 0
    property double countdownNow: Date.now()
    readonly property int countdownSeconds: invite ? Math.max(0, Math.floor((invite.expires - (inviteNow + Math.max(0, countdownNow - inviteShownAt))) / 1000)) : 0
    property bool editing: false
    property bool creatingEntry: false
    property bool chooseEntriesOpen: false
    property string chooseGroup: ""
    property var chooseTicked: ({})
    property string messageText: ""
    property bool messageError: false
    property double messageUntil: 0
    property string welcomeMode: "choices"
    property bool welcomeImport: false
    property var welcomeError: ""
    onSelectedPathChanged: {
        if (selectedPath.length === 0) {
            detailsEntry = ({})
            detailsFields = []
            detailsAttachments = []
            detailsTotp = ""
            detailsExpires = 0
            detailsLoading = false
            detailsLoaded = false
            detailsTab = "details"
            historyVersions = []
        }
    }
    property string dialogName: ""
    property string renameDeviceFingerprint: ""
    property bool renameDeviceOpen: false
    property string removeDeviceFingerprint: ""
    property bool removeDeviceOpen: false
    property bool emptyTrashOpen: false
    property string purgePath: ""
    property bool purgeOpen: false
    property bool changePasswordOpen: false
    property bool changeHiddenOpen: false
    property bool recordingShortcut: false
    property string recordedShortcut: ""
    property string lastError: ""
    property bool throttled: false
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property bool recoverOpen: false
    property string recoverError: ""
    property bool newerFormatOpen: false
    property bool deleteConfirmOpen: false
    property var deleteConfirmPaths: []
    property var importRowDetails: ({})
    readonly property string updateUrl: "https://andrew528i.github.io/tessera/"
    property bool duplicateOpen: false
    property string duplicatePath: ""
    property string duplicateMessage: ""
    property bool wizardBusy: false
    property var totpOffer: null
    property string pendingImportPath: ""
    property bool pendingEditorReload: false
    property bool wasUnlocked: false
    signal unlockedNow()
    property string pendingShowPath: ""
    property var importSources: []
    readonly property string ungrouped: "\u0000general"
    readonly property color errorColor: theme.danger
    readonly property var languages: [["system", qsTr("System default")], ["en", "English"], ["de", "Deutsch"], ["es", "Español"], ["fr", "Français"], ["it", "Italiano"], ["ja", "日本語"], ["pl", "Polski"], ["pt_BR", "Português (Brasil)"], ["ru", "Русский"]]
    readonly property var lockChoices: [[15, qsTr("15 minutes")], [60, qsTr("1 hour")], [240, qsTr("4 hours")], [1440, qsTr("24 hours")], [0, qsTr("Never")]]
    readonly property var clipboardChoices: [[15, qsTr("15 seconds")], [30, qsTr("30 seconds")], [60, qsTr("1 minute")], [120, qsTr("2 minutes")]]
    readonly property var generatorStyles: [["strong", qsTr("Strong")], ["words", qsTr("Words")], ["pin", qsTr("PIN")], ["letters", qsTr("Letters")], ["symbols", qsTr("Symbols")]]
    readonly property var themeChoices: [["system", qsTr("System")], ["light", qsTr("Light")], ["dark", qsTr("Dark")]]
    readonly property var generatorLengths: api ? JSON.parse(api.generatorLengths) : ({})
    readonly property var sectionNames: [["passwords", qsTr("Passwords")], ["devices", qsTr("Devices")], ["health", qsTr("Password check")], ["activity", qsTr("Journal")], ["importExport", qsTr("Import and export")], ["trash", qsTr("Trash")], ["settings", qsTr("Settings")]]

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
        function onWebsiteIconReady(site, icon, quality) { main.setWebsiteIcon(site, icon, quality) }
        function onImportOnboarding() { main.section = "importExport"; importExportView.startOnboarding() }
        function onImportRowReady(details) { main.setImportRowDetails(JSON.parse(details)) }
        function onPasswordChecked(ok, message) { main.setPasswordChecked(ok, message) }
        function onMainSectionChanged() { if (main.api && main.section !== main.api.mainSection) main.section = main.api.mainSection }
        function onMainShown() { main.present() }
        function onOpenEntryRequested(path) { main.showEntry(path) }
    }

    Connections {
        target: typeof Qt.styleHints !== "undefined" ? Qt.styleHints : null
        ignoreUnknownSignals: true
        function onColorSchemeChanged() { main.applyTheme() }
    }

    function present() {
        if (main.visibility === Window.Minimized) {
            main.visibility = Window.Windowed
        }
        main.show()
        main.raise()
        main.requestActivate()
    }

    Component.onCompleted: {
        if (main.api) {
            main.section = main.api.mainSection
        }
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
        if (main.addDeviceOpen) main.closeAddDevice()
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

    onThrottleSecondsChanged: {
        if (changePasswordDialog.opened) {
            const ok = changePasswordDialog.standardButton(Dialog.Ok)
            if (ok) ok.enabled = throttleSeconds === 0
        }
    }

    onSectionChanged: {
        openSection(section)
        openPendingImport()
    }

    function systemDarkNow() {
        if (api && typeof api.systemDark !== "undefined") {
            return !!api.systemDark
        }
        if (typeof Qt.styleHints === "undefined" || !Qt.styleHints) {
            return true
        }
        return Qt.styleHints.colorScheme !== Qt.ColorScheme.Light
    }

    function applyTheme() {
        const state = ThemeJs.state()
        const mode = (settings && settings.theme) ? settings.theme : "system"
        const systemDark = systemDarkNow()
        if (state.mode !== mode) {
            state.mode = mode
        }
        if (state.systemDark !== systemDark) {
            state.systemDark = systemDark
        }
        if (api && api.applyThemeDark) {
            api.applyThemeDark(state.dark)
        }
    }

    function reloadSettings() {
        if (!api) {
            return
        }
        settings = JSON.parse(api.settingsJson())
        applyTheme()
        if (status.known === undefined) {
            reloadStatus()
        }
    }

    function reloadStatus() {
        if (!api) {
            return
        }
        status = JSON.parse(api.statusJson())
        const unlocked = !!(status.known && status.vault && status.unlocked)
        if (unlocked && !wasUnlocked && (editing || creatingEntry)) {
            unlockedNow()
        }
        wasUnlocked = unlocked
        reloadSources()
        openPendingImport()
    }

    function reloadSources() {
        if (!api || !api.importSources) {
            return
        }
        importSources = JSON.parse(api.importSources())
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
        } else if (name === "importExport") {
            reloadSources()
        } else if (name === "passwords") {
            refreshDevicesIfJoining()
        }
    }

    function setActivity(list) {
        activityView.setItems(list)
    }

    function setUndoPreview(preview) {
        activityView.setUndoPreview(preview)
    }

    function setImportPreview(preview, request) {
        importExportView.setPreview(preview, request)
    }

    function setImportReport(report) {
        importExportView.setReport(report)
    }

    function importFailed(message, kind, request) {
        wizardBusy = false
        lastError = ""
        importExportView.openFailed(message, kind, request)
    }

    function exportFinished(message) {
        importExportView.finishExport(message)
    }

    function exportFailed(message, kind) {
        wizardBusy = false
        lastError = ""
        importExportView.exportFailed(message, kind)
    }

    function showMessage(text, error) {
        messageText = text || ""
        messageError = !!error
        messageUntil = Date.now() + 6000
        messageTimer.restart()
    }

    function mutationFinished(message) {
        showMessage(message, false)
        if (selectedPath.length > 0 && !editing && !creatingEntry && entries.some(entry => entry.path === selectedPath)) {
            selectEntry(selectedPath)
        }
    }

    function clearSecrets() {
        passwords.resetEditor()
        main.editorResetRequested()
        editing = false
        creatingEntry = false
        pendingEditorPath = ""
        pendingEditorValues = ({})
        pendingEditorSnapshot = ""
        pendingEditorProtected = []
        pendingEditorTotp = ""
        detailsEntry = ({})
        detailsFields = []
        detailsAttachments = []
        detailsTotp = ""
        detailsExpires = 0
        detailsLoaded = false
        detailsLoading = false
        selectedPath = ""
        selectedPaths = []
        entries = []
        groupPaths = []
        historyVersions = []
        devices = []
        trash = []
        health = ({ "reused": [], "weak": [] })
        listen = ({ "enabled": false, "managed": false, "address": "", "port": 7700 })
        invite = null
        pendingImportPath = ""
        chooseEntriesOpen = false
        chooseTicked = ({})
        duplicateOpen = false
        totpOffer = null
        if (totpOfferDialog.opened) {
            totpOfferDialog.close()
        }
        recoverOpen = false
        recoverError = ""
        recoverPassword.text = ""
        changePasswordOpen = false
        changeCurrent.text = ""
        changeNew.text = ""
        changeRepeat.text = ""
        changeHiddenOpen = false
        changeHidden.text = ""
        changeHiddenRepeat.text = ""
        unlock.clearPassword()
        welcome.clearPasswords()
        importExportView.reset()
        activityView.reset()
        lastError = ""
        messageText = ""
        messageUntil = 0
        if (addDeviceOpen) {
            addDeviceOpen = false
            temporaryListen = false
            invite = null
            joiningResult = ""
            pollTimer.stop()
            countdownTimer.stop()
            showMessage(qsTr("The vault locked, so other devices can no longer connect."), true)
        }
    }

    function selectSection(name) {
        section = name
        api.openMain(name)
    }

    function openImport(path) {
        if (!path) {
            return
        }
        pendingImportPath = path
        selectSection("importExport")
        openPendingImport()
    }

    function openPendingImport() {
        if (pendingImportPath.length === 0 || section !== "importExport" || !status.known || !status.vault || !status.unlocked) {
            return
        }
        const path = pendingImportPath
        pendingImportPath = ""
        importExportView.openFile(path)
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
        if (main.selectedPath.length > 0 && main.detailsLoading && !editing && !creatingEntry) {
            selectEntry(main.selectedPath)
        }
        if (pendingShowPath.length > 0 && itemById(pendingShowPath).path) {
            const path = pendingShowPath
            pendingShowPath = ""
            selectEntry(path)
        }
    }

    function searchCandidates(list) {
        return list.map(entry => ({
            "title": entry.title || "",
            "username": entry.username || "",
            "urls": (entry.urls || entry.url || "").split("\n").filter(url => url.length > 0),
            "group": entry.group || "",
            "tags": entry.tags || "",
            "touched": Math.round((entry.recent || 0) * 1000),
            "boost": 0
        }))
    }

    function rankSearch(list, query) {
        const ranked = api.searchEntries(JSON.stringify(searchCandidates(list)), query)
        return typeof ranked === "string" ? JSON.parse(ranked) : ranked
    }

    function filtered() {
        return Groups.filterEntries(entries, searchText, (candidates, query) => rankSearch(candidates, query), currentGroup, ungrouped, "")
    }

    function groupList() {
        return Groups.buildGroups(entries, groupPaths, ungrouped).groups
    }

    function selectEntry(path) {
        selectedPath = path
        detailsEntry = entries.find(entry => entry.path === path) || ({})
        detailsTab = "details"
        detailsFields = []
        detailsLoading = true
        detailsLoaded = false
        lastError = ""
        api.loadDetails(path, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
    }

    function setDetails(path, fields, attachments, totp, validUntil) {
        if (path !== selectedPath) {
            return
        }
        detailsFields = fields
        detailsAttachments = attachments || []
        detailsLoaded = true
        detailsLoading = false
        detailsTotp = totp || ""
        detailsExpires = validUntil || 0
        if (messageText.length === 0 || !messageError) {
            lastError = ""
        }
    }

    function selectAllVisible() {
        const paths = main.filtered().map(entry => entry.path)
        main.selectedPaths = paths
        if (paths.length > 0 && main.selectedPath === "") {
            main.selectedPath = paths[0]
            main.detailsEntry = entries.find(entry => entry.path === paths[0]) || ({})
        }
    }

    function moveSelection(delta, extend) {
        const visible = main.filtered()
        if (visible.length === 0) {
            return
        }
        let index = visible.findIndex(entry => entry.path === main.selectedPath)
        index = index < 0 ? (delta > 0 ? 0 : visible.length - 1) : Math.max(0, Math.min(visible.length - 1, index + delta))
        const path = visible[index].path
        if (extend) {
            const selected = main.selectedPaths.length > 0 ? main.selectedPaths.slice() : (main.selectedPath.length > 0 ? [main.selectedPath] : [])
            if (selected.indexOf(path) < 0) {
                selected.push(path)
            }
            main.selectedPaths = selected
        } else {
            main.selectedPaths = []
        }
        main.selectEntry(path)
        passwords.scrollToEntry(index)
    }

    function itemById(id) {
        return entries.find(entry => entry.path === id) || ({})
    }

    function showEntry(path) {
        if (!path || path.length === 0) {
            return
        }
        section = "passwords"
        if (itemById(path).path) {
            pendingShowPath = ""
            selectEntry(path)
        } else {
            pendingShowPath = path
        }
    }

    function openEntryById(id) {
        section = "passwords"
        selectedPath = id
        const entry = itemById(id)
        if (entry.path) {
            selectEntry(id)
        }
    }

    function reportEditorState() {
        if (!api) {
            return
        }
        const open = editing || creatingEntry
        api.noteEditor("main", open, open ? pendingEditorPath : "")
    }

    function startNew(group) {
        if (!api) {
            return
        }
        creatingEntry = true
        editing = false
        pendingEditorPath = ""
        reportEditorState()
        api.editEntry("")
    }

    function startEdit() {
        if (!selectedPath) {
            return
        }
        creatingEntry = false
        editing = true
        pendingEditorPath = selectedPath
        reportEditorState()
        api.editEntry(selectedPath)
    }

    function setEditorValues(path, values, snapshot, protectedList) {
        if ((!editing && !creatingEntry) || (path || "") !== (pendingEditorPath || "")) {
            return
        }
        pendingEditorPath = path || ""
        pendingEditorValues = values || ({})
        pendingEditorSnapshot = snapshot || ""
        pendingEditorProtected = protectedList || []
        editorValuesRequested()
        reportEditorState()
        if (editing || creatingEntry) {
            section = "passwords"
        }
    }

    function setEditorTotp(path, uri, replace, oldAccount, newAccount, site) {
        if ((editing || creatingEntry) && pendingEditorPath === path) {
            pendingEditorTotp = uri || ""
            pendingEditorTotpReplace = !!replace
            pendingEditorTotpOld = oldAccount || ""
            pendingEditorTotpNew = newAccount || ""
            pendingEditorTotpSite = site || ""
            editorTotpRequested()
        } else {
            api.reofferTotp(uri)
        }
    }

    function showTotpOffer(data) {
        totpOffer = data
        totpOfferDialog.open()
    }

    function setWebsiteIcon(site, icon, quality) {
        const items = entries.slice()
        let changed = false
        for (let index = 0; index < items.length; ++index) {
            const entry = items[index]
            const matches = entry.site === site
                || (("\n" + (entry.sites || entry.site || "") + "\n").indexOf("\n" + site + "\n") >= 0 && quality > (entry.iconQuality || 0))
            if (matches) {
                items[index] = Object.assign({}, entry, { "site": site, "icon": icon, "iconQuality": quality })
                changed = true
            }
        }
        if (changed) {
            entries = items
        }
        if (detailsEntry && detailsEntry.site === site) {
            detailsEntry = Object.assign({}, detailsEntry, { "icon": icon })
        }
    }

    function showDuplicate(path, message) {
        duplicatePath = path
        duplicateMessage = message
        duplicateOpen = true
    }

    function openDuplicateSaved() {
        const path = duplicatePath
        duplicateOpen = false
        main.editorResetRequested()
        editing = false
        creatingEntry = false
        section = "passwords"
        if (path && path.length > 0) {
            selectEntry(path)
        }
    }

    function openRecovery() {
        recoverError = ""
        recoverOpen = true
    }

    function submitRecovery() {
        if (recoverPassword.text.length === 0 || !main.api) {
            return
        }
        main.api.recover(recoverPassword.text)
    }

    function editorSaved(path) {
        editing = false
        creatingEntry = false
        selectedPath = path
        detailsEntry = ({ "path": path })
        detailsFields = []
        detailsTab = "details"
        detailsLoaded = false
        detailsLoading = true
        duplicateOpen = false
        main.editorResetRequested()
        reportEditorState()
    }

    function handleScreen(screen, data) {
        if (screen === "devices") {
            main.setDevices(data)
        } else if (screen === "invite") {
            main.showInvite(data)
        } else if (screen === "listen") {
            const wasEnabled = main.listen.enabled
            main.listen = data
            if (main.addDeviceOpen && main.temporaryListen && wasEnabled && !data.enabled) {
                main.temporaryListen = false
                main.closeAddDevice(true)
                main.showMessage(qsTr("The vault locked, so other devices can no longer connect."), true)
            }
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
        main.editorResetRequested()
        reportEditorState()
    }

    function deleteSelected() {
        const paths = selectedPaths.length > 0 ? selectedPaths : (selectedPath ? [selectedPath] : [])
        if (paths.length === 0) {
            return
        }
        if (paths.length === 1) {
            applyDelete(paths)
            return
        }
        deleteConfirmPaths = paths
        deleteConfirmOpen = true
    }

    function applyDelete(paths) {
        api.deleteEntries(JSON.stringify(paths))
        selectedPaths = []
        if (paths.indexOf(selectedPath) >= 0) {
            selectedPath = ""
            detailsEntry = ({})
        }
    }

    function confirmDeleteSelected() {
        const paths = deleteConfirmPaths.slice()
        deleteConfirmOpen = false
        if (paths.length === 0) {
            return
        }
        applyDelete(paths)
    }

    function clearSelection() {
        selectedPaths = []
    }

    function groupCount(name) {
        if (!name) {
            return entries.filter(entry => !entry.group).length
        }
        return entries.filter(entry => entry.group === name || (entry.group && entry.group.startsWith(name + " / "))).length
    }

    function moveCurrentGroup(delta) {
        const names = main.groupList()
        const at = names.indexOf(main.currentGroup)
        if (at < 0) {
            return
        }
        const target = Math.max(0, Math.min(names.length - 1, at + delta))
        if (target !== at) {
            main.api.moveGroup(main.currentGroup, target)
        }
    }

    function moveGroupChip(from, to) {
        const chips = Groups.buildGroups(main.entries, main.groupPaths, main.ungrouped).chips
        const names = Groups.buildGroups(main.entries, main.groupPaths, main.ungrouped).groups
        if (from < 0 || from >= chips.length || to < 0 || to >= chips.length) {
            return
        }
        const moving = chips[from].name
        if (moving === "" || moving === main.ungrouped || names.indexOf(moving) < 0) {
            return
        }
        const offset = chips.length - names.length
        const target = Math.max(0, Math.min(names.length - 1, to - offset))
        if (target !== names.indexOf(moving)) {
            main.api.moveGroup(moving, target)
        }
    }

    function selectionCommonGroup() {
        const paths = selectedPaths.length > 0 ? selectedPaths : (selectedPath ? [selectedPath] : [])
        if (paths.length === 0) {
            return null
        }
        const groups = paths.map(path => itemById(path).group || "")
        return groups.every(group => group === groups[0]) ? groups[0] : null
    }

    function selectionMoveGroups() {
        const current = selectionCommonGroup()
        return groupList().filter(name => name !== current)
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
        api.moveEntries(JSON.stringify(moves), JSON.stringify(previous), group || "")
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
        groupDialogTitle = qsTr("New group")
        groupDialogEdit = false
        groupDialogOpen = true
    }
    property string groupDialogTitle: "New group"
    property bool groupDialogEdit: false
    property bool groupDialogOpen: false
    property string groupDialogName: ""

    function renameGroupFromMenu(name) {
        groupDialogTitle = qsTr("Rename group")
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
        if (!name || name === ungrouped) {
            return
        }
        groupDeleteDialog.openFor(name, groupCount(name), groupList().filter(group => group !== name))
    }

    function targetJson(trash, destination) {
        if (trash) {
            return JSON.stringify({ "kind": "trash" })
        }
        if (destination && destination.length > 0) {
            return JSON.stringify({ "kind": "group", "name": destination })
        }
        return JSON.stringify({ "kind": "group" })
    }

    function setImportRowDetails(details) {
        importRowDetails = details || ({})
        importExportView.setRowDetails(importRowDetails)
    }

    function setPasswordChecked(ok, message) {
        importExportView.setPasswordChecked(ok, message)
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
            api.moveEntries(JSON.stringify(moves), JSON.stringify(previous), "")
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
                joiningResult = qsTr("%1 joined the vault and is syncing now.").arg(joined.name)
                joinedTimer.start()
            }
        }
    }

    function userActivity() { if (api && api.touch) api.touch() }
    property bool temporaryListen: false
    function openAddDevice() {
        temporaryListen = false
        baselineDevices = devices.slice()
        invite = null
        joiningName = ""
        joiningResult = ""
        api.loadListen()
        addDeviceOpen = true
    }
    property bool addDeviceOpen: false

    function showInvite(data) {
        inviteNow = main.status.now ? Number(main.status.now) : Date.now()
        inviteShownAt = Date.now()
        countdownNow = Date.now()
        invite = data
        baselineDevices = devices.slice()
        pollTimer.restart()
        countdownTimer.restart()
    }

    function closeAddDevice(quiet) {
        addDeviceOpen = false
        invite = null
        joiningResult = ""
        pollTimer.stop()
        countdownTimer.stop()
        if (temporaryListen) {
            temporaryListen = false
            if (!quiet) api.setListen(false, false)
        }
        if (!quiet) api.loadDevices()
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
        return Groups.ago(Math.max(0, Math.floor(((main.status.now ? Number(main.status.now) : Date.now()) - millis) / 1000)))
    }

    function currentLanguageLabel() {
        const code = settings.language || "system"
        for (let index = 0; index < languages.length; ++index) {
            if (languages[index][0] === code) {
                return languages[index][1]
            }
        }
        return qsTr("System default")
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



    function copy(text, label) {
        api.copyValue(text, label || qsTr("Copied"), Date.now() / 1000 + 15, true)
        showMessage(label || qsTr("Copied"), false)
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
    Timer { id: countdownTimer; interval: 1000; repeat: true; running: main.invite !== null; onTriggered: main.countdownNow = Date.now() }
    Timer { id: joinedTimer; interval: 1600; onTriggered: main.closeAddDevice() }
    Timer { id: statusTimer; interval: 30000; repeat: true; running: true; onTriggered: main.api.requestStatus() }

    signal focusSearchRequested()
    signal editorResetRequested()
    signal editorValuesRequested()
    signal editorTotpRequested()
    property string pendingEditorPath: ""
    property var pendingEditorValues: ({})
    property string pendingEditorSnapshot: ""
    property var pendingEditorProtected: []
    property string pendingEditorTotp: ""
    property bool pendingEditorTotpReplace: false
    property string pendingEditorTotpOld: ""
    property string pendingEditorTotpNew: ""
    property string pendingEditorTotpSite: ""
    Shortcut { sequence: "Ctrl+F"; enabled: main.visible; onActivated: { main.section = "passwords"; main.focusSearchRequested() } }
    Shortcut { sequence: "Ctrl+N"; enabled: main.visible; onActivated: main.startNew("") }
    Shortcut { sequence: "Ctrl+E"; enabled: main.visible; onActivated: main.startEdit() }
    Shortcut { sequence: "Delete"; enabled: main.visible && main.section === "passwords" && !main.editing; onActivated: main.deleteSelected() }
    Shortcut { sequence: "Ctrl+,"; enabled: main.visible; onActivated: main.selectSection("settings") }
    Shortcut { sequence: "F5"; enabled: main.visible; onActivated: main.api.syncNow() }
    Shortcut { sequence: "Ctrl+L"; enabled: main.visible; onActivated: main.api.lock() }
    Shortcut { sequence: "Ctrl+W"; enabled: main.visible; onActivated: main.close() }

    Rectangle {
        anchors.fill: parent
        color: theme.window
        z: -1
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            id: sidebar
            objectName: "sidebar"
            visible: main.status.known && !!main.status.vault && !(main.section === "importExport" && importExportView.onboarding)
            Layout.preferredWidth: main.width < 980 ? 144 : 228
            Layout.minimumWidth: main.width < 980 ? 144 : 228
            Layout.maximumWidth: 228
            Layout.fillHeight: true
            color: theme.base
            border.width: 0

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: main.width < 980 ? 6 : 12
                spacing: main.height < 560 ? 4 : 6

                RowLayout {
                    Layout.leftMargin: 8
                    Layout.topMargin: 4
                    Layout.bottomMargin: 6
                    spacing: 8
                    Mark {
                        objectName: "sidebarMark"
                        size: 14
                        Layout.alignment: Qt.AlignVCenter
                    }
                    Label {
                        text: qsTr("Tessera")
                        color: theme.windowText
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                        Layout.alignment: Qt.AlignVCenter
                    }
                }

                Repeater {
                    model: main.sectionNames
                    delegate: Rectangle {
                        required property var modelData
                        required property int index
                        objectName: "section:" + modelData[0]
                        Layout.fillWidth: true
                        Layout.preferredHeight: main.height < 560 ? 28 : 34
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

                Item {
                    Layout.fillWidth: true
                    Layout.preferredHeight: statusLabel.implicitHeight
                    Label {
                        id: statusLabel
                        objectName: "statusLine"
                        width: parent.width
                        text: main.statusLine()
                        color: main.status.syncError ? theme.danger : main.status.newerFormat === true && main.status.unlocked === true ? theme.warning : theme.placeholderText
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                    }
                    MouseArea {
                        anchors.fill: parent
                        enabled: main.status.newerFormat === true && main.status.unlocked === true
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        Accessible.role: Accessible.Link
                        Accessible.name: statusLabel.text
                        onClicked: main.newerFormatOpen = true
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    OverlayButton {
                        objectName: "sidebarLockButton"
                        variant: "quiet"
                        icon.source: Qt.resolvedUrl(main.status.unlocked ? "icons/lock.svg" : "icons/unlock.svg")
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        onClicked: main.status.unlocked ? main.api.lock() : main.showUnlockPanel()
                        Accessible.role: Accessible.Button
                        Accessible.name: main.status.unlocked ? qsTr("Lock") : qsTr("Unlock…")
                        ToolTip.visible: hovered
                        ToolTip.text: main.status.unlocked ? qsTr("Lock") + " (Ctrl+L)" : qsTr("Unlock…")
                    }
                    OverlayButton {
                        objectName: "sidebarSyncButton"
                        variant: "quiet"
                        icon.source: Qt.resolvedUrl("icons/sync.svg")
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !!main.status.unlocked && !main.status.syncing
                        onClicked: main.api.syncNow()
                        Accessible.role: Accessible.Button
                        Accessible.name: main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")
                        ToolTip.visible: hovered
                        ToolTip.text: (main.status.syncing ? qsTr("Syncing…") : qsTr("Sync now")) + " (F5)"
                    }
                    Item { Layout.fillWidth: true }
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: main.width < 980 ? 6 : 16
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
                        text: qsTr("Undo")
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
                        id: passwords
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
                            id: activityView
                            anchors.top: parent.top
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: Math.min(parent.width, 680)
                            height: implicitHeight
                            objectName: "mainActivity"
                            busy: false
                            embedded: true
                            dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
                            onCloseRequested: main.selectSection("passwords")
                            onUndoPreviewRequested: id => main.api.undoPreview(id)
                            onUndoImportRequested: id => main.api.undoImport(id)
                        }
                    }

                    Item {
                        anchors.fill: parent
                        visible: main.section === "importExport"
                        ImportExport {
                            id: importExportView
                            maxHeight: parent.height
                            objectName: "mainImportExport"
                            width: importExportView.onboarding || importExportView.embedded ? Math.min(importExportView.columnWidth, parent.width - (importExportView.onboarding ? 32 : 0)) : parent.width
                            height: implicitHeight
                            x: importExportView.onboarding || importExportView.embedded ? Math.round((parent.width - width) / 2) : 0
                            y: importExportView.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
                            busy: false
                            sources: main.importSources
                            embedded: true
                            throttleSeconds: main.throttleSeconds
                            throttleMessage: main.throttleMessage
                            fileExists: path => main.api.fileExists(path)
                            onCloseRequested: main.selectSection("passwords")
                            onNotify: message => main.showMessage(message, false)
                            onPreviewRequested: (path, password, keyFile, request) => main.api.previewImport(path, password, keyFile, request)
                            onRowPreviewRequested: (path, password, keyFile, key) => main.api.previewImportRow(path, password, keyFile, key)
                            onVerifyRequested: password => main.api.verifyPassword(password)
                            onImportRequested: (path, password, keyFile, placement, group) => main.api.importFile(path, password, keyFile, placement, group)
                            onExportRequested: (password, path) => main.api.exportFile(password, path)
                            onHealthRequested: {
                                if (importExportView.onboarding) {
                                    importExportView.finishOnboarding()
                                }
                                main.selectSection("health")
                            }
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

        }
    }

    ChooseEntriesDialog {
        id: chooseDialog
        anchors.fill: parent
        z: 50
        visible: main.chooseEntriesOpen
        objectName: "chooseEntriesDialog"
    }

    AddDeviceDialog {
        id: addDeviceDialog
        anchors.fill: parent
        z: 50
        visible: main.addDeviceOpen
        objectName: "addDeviceDialog"
    }

    component LabeledField: ColumnLayout {
        id: labeledRoot
        property string label: ""
        property alias text: field.text
        property alias field: field
        property bool secret: false
        property bool echo: false
        property string hint: ""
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
        Label { visible: labeledRoot.hint.length > 0 && field.text.length === 0; text: labeledRoot.hint; color: theme.placeholderText; font.pixelSize: 11 }
    }

    component WelcomePanel: Item {
        id: welcomeRoot
        property bool createHidden: false
        function goto(mode) { main.welcomeMode = mode; main.wizardError = ""; createHidden = false }
        function clearPasswords() {
            createPassword.text = ""
            createRepeat.text = ""
            createHiddenPassword.text = ""
            createHiddenRepeat.text = ""
            joinPassword.text = ""
            createHidden = false
        }
        function submitCreate() { main.api.initVault(createPassword.field.text, createRepeat.field.text, createName.field.text, main.welcomeImport, createHidden ? createHiddenPassword.field.text : "", createHidden ? createHiddenRepeat.field.text : "") }
        function submitJoin() { main.api.joinVault(joinLink.field.text, joinPassword.field.text, joinName.field.text) }
        ColumnLayout {
            objectName: "welcomeChoices"
            anchors.centerIn: parent
            width: Math.min(600, parent.width)
            spacing: 10
            visible: main.welcomeMode === "choices"
            Mark {
                objectName: "welcomeMark"
                Layout.alignment: Qt.AlignHCenter
                size: 56
            }
            Label {
                objectName: "welcomeTitle"
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("Tessera")
                color: theme.windowText
                font.pixelSize: 28
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "welcomeSubtitle"
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: qsTr("Your passwords live encrypted on your own devices and sync between them directly")
                color: theme.placeholderText
                font.pixelSize: 13
            }
            Item { Layout.preferredHeight: 10 }
            OverlayButton {
                objectName: "welcomeCreateButton"
                variant: "primary"
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: 260
                Layout.preferredHeight: 36
                text: qsTr("Create a new vault")
                onClicked: { main.welcomeImport = false; parent.parent.goto("create") }
            }
            OverlayButton {
                objectName: "welcomeImportButton"
                variant: "quiet"
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("Moving from another password manager?")
                onClicked: { main.welcomeImport = true; parent.parent.goto("create") }
            }
            OverlayButton {
                objectName: "welcomeJoinButton"
                variant: "quiet"
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("I already use Tessera on another device")
                onClicked: { main.welcomeImport = false; parent.parent.goto("join") }
            }
        }
        ColumnLayout {
            objectName: "welcomeCreate"
            anchors.centerIn: parent
            width: Math.min(420, parent.width)
            spacing: 10
            visible: main.welcomeMode === "create"
            Label { text: qsTr("Create a new vault"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            LabeledField { id: createPassword; objectName: "createPassword"; label: qsTr("Master password (at least 8 characters)"); secret: true; echo: false }
            LabeledField { id: createRepeat; objectName: "createRepeat"; label: qsTr("Repeat the password"); secret: true }
            LabeledField { id: createName; objectName: "createName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name") }
            OverlayButton { objectName: "createHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Add a hidden space (optional)"); onClicked: welcomeRoot.createHidden = !welcomeRoot.createHidden }
            LabeledField { visible: welcomeRoot.createHidden; id: createHiddenPassword; objectName: "createHiddenPassword"; label: qsTr("Hidden password (at least 8 characters)"); secret: true }
            LabeledField { visible: welcomeRoot.createHidden; id: createHiddenRepeat; objectName: "createHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true }
            Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                OverlayButton { objectName: "createSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Creating…") : qsTr("Create vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitCreate() }
                OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
            }
        }
        ColumnLayout {
            objectName: "welcomeJoin"
            anchors.centerIn: parent
            width: Math.min(420, parent.width)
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
            LabeledField { id: joinName; objectName: "joinName"; label: qsTr("Device name"); hint: qsTr("Blank uses this computer's name") }
            Label { visible: main.wizardError.length > 0; text: main.wizardError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                OverlayButton { objectName: "joinSubmit"; variant: "primary"; text: main.wizardBusy ? qsTr("Joining…") : qsTr("Join the vault"); enabled: !main.wizardBusy; onClicked: welcomeRoot.submitJoin() }
                OverlayButton { text: qsTr("Back"); onClicked: main.welcomeMode = "choices" }
            }
        }
    }

    component UnlockPanel: Item {
        function clearPassword() { mainUnlockPassword.text = "" }
        ColumnLayout {
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.topMargin: 16
            width: Math.min(360, parent.width)
            spacing: 10
            Label { text: qsTr("Unlock Tessera"); color: theme.windowText; font.pixelSize: 18; font.weight: Font.DemiBold }
            LabeledField { id: mainUnlockPassword; objectName: "mainUnlockPassword"; label: qsTr("Master password"); secret: true; function submit() { if (!main.throttled) main.api.unlock(mainUnlockPassword.text) } }
            Label { objectName: "mainUnlockThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: 12 }
            OverlayButton {
                objectName: "mainUnlockButton"
                variant: "primary"
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                text: qsTr("Unlock")
                enabled: mainUnlockPassword.text.length > 0 && !main.throttled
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
        function resetEditor() { editorForm.reset() }
        function scrollToEntry(index) { entryList.positionViewAtIndex(index, ListView.Contain) }
        Connections {
            target: main
            function onFocusSearchRequested() { searchField.focusInput() }
            function onEditorResetRequested() { editorForm.reset() }
            function onUnlockedNow() {
                if (editorForm.originalPath.length > 0 && !editorForm.creating && main.status.unlocked) {
                    main.pendingEditorReload = true
                    main.api.editEntry(editorForm.originalPath)
                }
            }
            function onEditorValuesRequested() {
                const path = main.pendingEditorPath
                const entry = path && path.length > 0 ? main.itemById(path) : {}
                if (main.pendingEditorReload) {
                    main.pendingEditorReload = false
                    editorForm.reloadValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected)
                    main.reportEditorState()
                    return
                }
                editorForm.start(entry && entry.path ? entry : {}, !(path && path.length > 0))
                editorForm.setValues(main.pendingEditorValues, main.pendingEditorSnapshot, main.pendingEditorProtected)
                if (path && path.length > 0) {
                    editorForm.originalPath = path
                    editorForm.creating = false
                }
            }
            function onEditorTotpRequested() {
                editorForm.setTotp(main.pendingEditorTotp, main.pendingEditorTotpReplace, main.pendingEditorTotpOld, main.pendingEditorTotpNew, main.pendingEditorTotpSite)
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
            onActivated: main.moveSelection(1, false)
        }
        Shortcut {
            sequence: "Up"
            enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
            onActivated: main.moveSelection(-1, false)
        }
        Shortcut {
            sequence: "Shift+Down"
            enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
            onActivated: main.moveSelection(1, true)
        }
        Shortcut {
            sequence: "Shift+Up"
            enabled: main.section === "passwords" && !main.editing && !main.creatingEntry && !searchField.active
            onActivated: main.moveSelection(-1, true)
        }
        RowLayout {
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(parent.width, 1080)
            spacing: main.width < 980 ? 6 : 12

            ColumnLayout {
                Layout.minimumWidth: main.width < 980 ? 150 : 280
                Layout.preferredWidth: main.width < 980 ? 164 : 320
                Layout.maximumWidth: main.width < 980 ? 172 : 360
                Layout.fillHeight: true
                spacing: 8

                Rectangle {
                    id: setupCard
                    visible: !main.settings.setupDone && main.status.recovery !== true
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
                        Flow {
                            Layout.fillWidth: true
                            Layout.preferredHeight: implicitHeight
                            spacing: 6
                            OverlayButton { objectName: "setupUseShortcut"; variant: "quiet"; fontSize: 11; text: qsTr("Use %1").arg(main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : "Super+P"); onClicked: main.api.setShortcut(main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : "Super+P") }
                            OverlayButton { objectName: "setupAutostart"; variant: main.settings.autostart ? "primary" : "normal"; fontSize: 11; text: qsTr("Start at login"); onClicked: main.api.setAutostart(!main.settings.autostart) }
                            OverlayButton { objectName: "setupDismiss"; variant: "quiet"; fontSize: 11; text: qsTr("Dismiss"); onClicked: main.api.dismissSetup() }
                        }
                    }
                }

                Rectangle {
                    objectName: "recoveryBanner"
                    visible: main.status.recovery === true
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible ? recoveryColumn.implicitHeight + 20 : 0
                    radius: 8
                    color: theme.base
                    border.width: 1
                    border.color: theme.warning
                    ColumnLayout {
                        id: recoveryColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: 10
                        spacing: 6
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Recover changes"); color: theme.warning; font.pixelSize: 12; font.weight: Font.DemiBold }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            text: qsTr("The master password was changed on two devices at the same moment. Some changes on this computer were saved under the other password.")
                            color: theme.windowText
                            font.pixelSize: 11
                        }
                        OverlayButton { objectName: "recoveryBannerButton"; fontSize: 11; variant: "primary"; text: qsTr("Recover changes…"); onClicked: main.openRecovery() }
                    }
                }

                SearchBox {
                    id: searchField
                    objectName: "mainSearch"
                    Layout.fillWidth: true
                    placeholder: qsTr("Search")
                    onPreviousRequested: function() { main.moveSelection(-1, false) }
                    onEdited: function(text) { main.searchText = text }
                    onEscapePressed: function() { main.searchText = "" }
                    onNextRequested: function() { main.moveSelection(1, false) }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: main.selectedPaths.length === 0
                    spacing: main.width < 980 ? 4 : 6
                    ChipStrip {
                        id: groupStrip
                        objectName: "mainGroupStrip"
                        prefix: "maingroup"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 28
                        model: Groups.buildGroups(main.entries, main.groupPaths, main.ungrouped).chips
                        current: main.currentGroup
                        background: theme.window
                        reorderable: true
                        onPicked: name => { main.currentGroup = name; entryList.currentIndex = -1 }
                        onDropped: name => { main.currentGroup = name; main.moveSelectedTo(name === main.ungrouped ? "" : name) }
                        onMoved: (from, to) => main.moveGroupChip(from, to)
                    }
                    OverlayButton {
                        objectName: "mainNewEntryButton"
                        variant: "quiet"
                        text: "+"
                        fontSize: main.width < 980 ? 16 : 18
                        Layout.preferredWidth: main.width < 980 ? 28 : 32
                        Layout.preferredHeight: 28
                        onClicked: main.startNew(main.currentGroup)
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("New entry (Ctrl+N)")
                    }
                    OverlayButton {
                        objectName: "groupMenuButton"
                        variant: "quiet"
                        text: "⋯"
                        fontSize: main.width < 980 ? 12 : 14
                        Layout.preferredWidth: main.width < 980 ? 28 : 32
                        Layout.preferredHeight: 28
                        onClicked: groupMenu.popup()
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("Group menu")
                    }
                }

                Flow {
                    objectName: "selectionBar"
                    Layout.fillWidth: true
                    Layout.preferredHeight: implicitHeight
                    visible: main.selectedPaths.length > 0
                    spacing: 6
                    Label {
                        objectName: "selectionCount"
                        text: qsTr("%1 selected").arg(main.selectedPaths.length)
                        color: theme.windowText
                        font.pixelSize: 12
                    }
                    OverlayButton {
                        objectName: "selectionSelectAll"
                        variant: "quiet"
                        text: qsTr("Select all")
                        fontSize: 11
                        onClicked: main.selectAllVisible()
                    }
                    OverlayButton {
                        objectName: "selectionMove"
                        variant: "quiet"
                        text: qsTr("Move to group")
                        fontSize: 11
                        onClicked: selectionMoveMenu.popup()
                    }
                    OverlayButton {
                        objectName: "selectionTrash"
                        variant: "danger"
                        text: qsTr("Move to trash")
                        fontSize: 11
                        onClicked: main.deleteSelected()
                    }
                    OverlayButton {
                        objectName: "selectionClear"
                        variant: "quiet"
                        text: qsTr("Cancel")
                        fontSize: 11
                        onClicked: main.clearSelection()
                    }
                }

                Menu {
                    id: selectionMoveMenu
                    objectName: "selectionMoveMenu"
                    MenuItem {
                        objectName: "selectionMoveGeneral"
                        visible: main.selectionCommonGroup() !== ""
                        text: qsTr("General")
                        onTriggered: main.moveSelectedTo("")
                    }
                    Instantiator {
                        model: main.selectionMoveGroups()
                        delegate: MenuItem {
                            required property string modelData
                            objectName: "selectionMoveGroup:" + modelData
                            text: modelData
                            onTriggered: main.moveSelectedTo(modelData)
                        }
                        onObjectAdded: (index, object) => selectionMoveMenu.insertItem(index + 1, object)
                        onObjectRemoved: (index, object) => selectionMoveMenu.removeItem(object)
                    }
                }

                Menu {
                    id: groupMenu
                    objectName: "groupMenu"
                    MenuItem { objectName: "groupNewEntry"; enabled: main.currentGroup.length > 0; text: qsTr("New entry here"); onTriggered: main.startNew(main.currentGroup) }
                    MenuItem { objectName: "groupChooseEntries"; enabled: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped && main.groupList().indexOf(main.currentGroup) >= 0; text: qsTr("Choose entries…"); onTriggered: main.chooseEntriesFor(main.currentGroup) }
                    MenuItem { objectName: "groupRename"; enabled: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped && main.groupList().indexOf(main.currentGroup) >= 0; text: qsTr("Rename"); onTriggered: main.renameGroupFromMenu(main.currentGroup) }
                    MenuItem { objectName: "groupCreate"; text: qsTr("New group…"); onTriggered: main.createGroupFromMenu() }
                    MenuSeparator {}
                    MenuItem { objectName: "groupMoveUp"; text: qsTr("Move up"); enabled: main.groupList().indexOf(main.currentGroup) > 0; onTriggered: main.moveCurrentGroup(-1) }
                    MenuItem { objectName: "groupMoveDown"; text: qsTr("Move down"); enabled: main.groupList().indexOf(main.currentGroup) >= 0 && main.groupList().indexOf(main.currentGroup) < main.groupList().length - 1; onTriggered: main.moveCurrentGroup(1) }
                    MenuSeparator {}
                    MenuItem { objectName: "groupDelete"; text: qsTr("Delete group"); enabled: main.currentGroup.length > 0 && main.groupList().indexOf(main.currentGroup) >= 0; onTriggered: main.deleteGroupFromMenu(main.currentGroup) }
                }

                ListView {
                    id: entryList
                    objectName: "mainEntryList"
                    Layout.fillWidth: true
                    Layout.fillHeight: main.filtered().length > 0
                    clip: true
                    spacing: 2
                    model: main.filtered()
                    currentIndex: -1
                    activeFocusOnTab: true
                    Accessible.role: Accessible.List
                    Accessible.name: qsTr("Passwords")
                    boundsBehavior: Flickable.StopAtBounds
                    Keys.onPressed: function(event) {
                        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                            main.moveSelection(event.key === Qt.Key_Down ? 1 : -1, (event.modifiers & Qt.ShiftModifier) !== 0)
                            event.accepted = true
                        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                            if (main.selectedPath.length > 0) {
                                main.startEdit()
                            }
                            event.accepted = true
                        } else if (event.key === Qt.Key_Delete) {
                            main.deleteSelected()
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
                                entryList.forceActiveFocus()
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
                                    model: main.selectionMoveGroups()
                                    delegate: MenuItem { required property var modelData; required property int index; text: modelData; onTriggered: main.moveSelectedTo(modelData) }
                                }
                                MenuSeparator {}
                                MenuItem { text: qsTr("New group…"); onTriggered: main.createGroupFromMenu() }
                                MenuItem { visible: main.selectionCommonGroup() !== ""; text: qsTr("General"); onTriggered: main.moveSelectedTo("") }
                            }
                            MenuItem { objectName: "entryTrash"; text: qsTr("Move to trash"); onTriggered: main.deleteSelected() }
                        }
                    }
                }

                Item {
                    objectName: "mainEmptyState"
                    visible: main.filtered().length === 0 && !main.editing && !main.creatingEntry
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    ColumnLayout {
                        anchors.centerIn: parent
                        width: parent.width - 20
                        spacing: 8
                        Label {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            text: main.entries.length === 0 ? qsTr("No entries yet") : (main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped ? qsTr("Nothing here yet") : qsTr("No matches"))
                            color: theme.placeholderText
                            font.pixelSize: 13
                        }
                        RowLayout {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: 8
                            visible: main.currentGroup.length > 0 && main.currentGroup !== main.ungrouped && main.entries.length > 0
                            OverlayButton {
                                objectName: "emptyChooseEntries"
                                variant: "primary"
                                text: qsTr("Choose entries…")
                                onClicked: main.chooseEntriesFor(main.currentGroup)
                            }
                            OverlayButton {
                                objectName: "emptyNewEntry"
                                text: qsTr("New entry here")
                                onClicked: main.startNew(main.currentGroup)
                            }
                        }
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
                    anchors.margins: main.width < 980 ? 6 : 12
                    spacing: 8
                    visible: !main.editing && !main.creatingEntry

                    RowLayout {
                        objectName: "detailsTabs"
                        Layout.fillWidth: true
                        spacing: 6
                        visible: main.selectedPath.length > 0
                        OverlayButton { objectName: "detailsTab"; variant: main.detailsTab === "details" ? "primary" : "quiet"; fontSize: 12; text: qsTr("Details"); enabled: main.selectedPath.length > 0; onClicked: main.detailsTab = "details" }
                        OverlayButton { objectName: "historyTab"; variant: main.detailsTab === "history" ? "primary" : "quiet"; fontSize: 12; text: qsTr("History"); enabled: main.selectedPath.length > 0; onClicked: main.openHistory() }
                        Item { Layout.fillWidth: true }
                    }

                    EntryDetails {
                        id: detailsPanel
                        objectName: "mainDetails"
                        visible: main.detailsTab === "details" && main.selectedPath.length > 0
                        Layout.fillWidth: true
                        Layout.fillHeight: false
                        embedded: true
                        maxFieldsHeight: 460
                        entry: main.detailsEntry
                        icon: main.detailsEntry.icon || ""
                        fields: main.detailsFields
                        attachments: main.detailsAttachments
                        totpCode: main.detailsTotp
                        expiresAt: main.detailsExpires
                        ready: main.detailsLoaded
                        fieldsLoaded: main.detailsLoaded
                        loading: main.detailsLoading
                        totpPeriod: main.detailsEntry.totpPeriod || 30
                        cardFace: main.api.cardFace
                        onCopyRequested: function(value, message, validUntil, sensitive) { main.api.copyValue(value, message, validUntil, sensitive) }
                        onWebsiteOpenRequested: url => main.api.openUrl(url)
                        onOpenRequested: main.api.openUrl(main.detailsEntry.url || "")
                        onEditRequested: main.startEdit()
                        onDeleteRequested: function(path) { main.deleteSelected() }
                        onRefreshRequested: main.api.loadDetails(main.selectedPath, !!main.detailsEntry.hasTotp, true, main.detailsEntry.totpPeriod || 30)
                        onPasskeyExportRequested: (path, password, file) => main.api.exportPasskey(path, password, file)
                        throttleSeconds: main.throttleSeconds
                        throttleMessage: main.throttleMessage
                        onCloseRequested: main.selectedPath = ""
                    }

                    Item {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        visible: main.detailsTab === "details" && main.selectedPath.length > 0
                    }

                    ListView {
                        id: historyList
                        objectName: "historyList"
                        visible: main.detailsTab === "history" && main.selectedPath.length > 0
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 4
                        model: main.historyVersions
                        delegate: Rectangle {
                            required property var modelData
                            width: historyList.width - 8
                            height: 58
                            radius: 6
                            color: theme.window
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 8
                                spacing: 8
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label {
                                        Layout.fillWidth: true
                                        text: main.timeAgo(modelData.at)
                                        color: theme.windowText
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData.fields.map(field => field.name).join(", ")
                                        color: theme.placeholderText
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                    }
                                }
                                OverlayButton {
                                    objectName: "restoreVersion:" + modelData.version.m
                                    Layout.preferredHeight: 28
                                    fontSize: 11
                                    text: qsTr("Restore")
                                    onClicked: { restoreVersionConfirm.version = modelData.version; restoreVersionConfirm.open() }
                                }
                            }
                        }
                    }
                    Label {
                        visible: main.detailsTab === "history" && main.selectedPath.length > 0 && main.historyVersions.length === 0
                        Layout.fillWidth: true
                        text: qsTr("No older versions yet")
                        color: theme.placeholderText
                        font.pixelSize: 12
                    }
                    Label {
                        objectName: "detailsEmpty"
                        visible: main.selectedPath.length === 0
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
                    anchors.centerIn: parent
                    width: Math.min(parent.width - 24, 560)
                    height: parent.height - 24
                    iconSource: main.detailsEntry.icon || ""
                    typedValue: (name, text) => main.api.typedValue(name, text)
                    typedShown: (name, value) => main.api.typedShown(name, value)
                    totpReplacement: (oldValue, newValue, site) => main.api ? main.api.totpReplacement(oldValue, newValue, site) : ""
                    sshKeys: main.api.sshKeys
                    groups: main.groupPaths.map(path => path.split("/").join(" / "))
                    maxCardsHeight: 500
                    onEdited: {}
                    onSaveRequested: function(request) { main.api.saveEntryFrom("main", JSON.stringify(request)) }
                    onGenerateRequested: {}
                    onTotpCaptureRequested: main.api.captureEditorTotp("main", editorForm.originalPath, editorForm.title.trim(), editorForm.totpUri)
                    onTotpDiscarded: {
                        main.api.discardEditorTotp("main", editorForm.originalPath)
                        main.showMessage(qsTr("The scanned code was not saved."), false)
                    }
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

    AppDialog {
        id: totpOfferDialog
        objectName: "totpOfferDialog"
        title: main.totpOffer
            ? (main.totpOffer.replace
                ? qsTr("Replace the code for %1 at %2?").arg(main.totpOffer.newAccount || main.totpOffer.username || "").arg(main.totpOffer.title)
                : qsTr("Save the code for %1?").arg(main.totpOffer.title))
            : ""
        message: main.totpOffer
            ? (main.totpOffer.replace
                ? qsTr("The saved code is for %1.").arg(main.totpOffer.oldAccount || main.totpOffer.username || main.totpOffer.title)
                : (main.totpOffer.username || ""))
            : ""
        messageObjectName: "totpOfferMessage"
        acceptText: main.totpOffer && main.totpOffer.replace ? qsTr("Replace") : qsTr("Save")
        rejectText: main.totpOffer && main.totpOffer.replace ? qsTr("Keep the old one") : qsTr("Cancel")
        acceptObjectName: "totpOfferAccept"
        rejectObjectName: "totpOfferReject"
        onAccepted: {
            if (main.totpOffer) {
                main.api.acceptTotpOffer()
            }
            main.totpOffer = null
        }
        onRejected: {
            if (main.totpOffer) {
                main.api.rejectTotpOffer()
            }
            main.totpOffer = null
        }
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
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(parent.width, 640)
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("Devices"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold; Layout.fillWidth: true }
                OverlayButton { objectName: "addDeviceButton"; variant: "primary"; text: qsTr("Add a device"); onClicked: main.openAddDevice() }
            }
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                Rectangle {
                    visible: main.devices.length > 0
                    width: parent.width
                    radius: 8
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true

                    height: Math.min(main.devices.length * 64, parent.height)
                    onHeightChanged: devicesList.forceLayout()

                    ListView {
                        id: devicesList
                        objectName: "devicesList"
                        anchors.fill: parent
                        clip: true
                        spacing: 0
                        model: main.devices
                        delegate: Rectangle {
                            required property var modelData
                            required property int index
                            objectName: "deviceRow:" + modelData.name
                            width: devicesList.width
                            height: 64
                            color: "transparent"

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 8
                                spacing: 10

                                DeviceIcon {
                                    kind: modelData.kind === "mobile" ? "mobile" : "computer"
                                    title: modelData.name
                                    size: 32
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 8
                                        Label {
                                            text: modelData.name
                                            color: theme.windowText
                                            font.pixelSize: 13
                                            font.weight: Font.DemiBold
                                            elide: Text.ElideRight
                                            Layout.maximumWidth: 240
                                        }
                                        Rectangle {
                                            visible: modelData.this
                                            Layout.alignment: Qt.AlignVCenter
                                            width: thisDeviceLabel.implicitWidth + 12
                                            height: 18
                                            radius: 9
                                            color: Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.16)
                                            Label {
                                                id: thisDeviceLabel
                                                anchors.centerIn: parent
                                                text: qsTr("This computer")
                                                color: theme.highlight
                                                font.pixelSize: 10
                                                font.weight: Font.DemiBold
                                            }
                                        }
                                        Item { Layout.fillWidth: true }
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        visible: text.length > 0
                                        text: modelData.this ? "" : (modelData.kind === "mobile" ? qsTr("Phone") : qsTr("Computer"))
                                            + (modelData.addresses && modelData.addresses.length > 0
                                                ? " · " + qsTr("online now")
                                                : (modelData.seen ? " · " + qsTr("last seen %1").arg(main.timeAgo(modelData.seen)) : ""))
                                        color: theme.placeholderText
                                        font.pixelSize: 11
                                    }
                                }
                                OverlayButton { objectName: "renameDevice:" + modelData.name; fontSize: 11; text: qsTr("Rename"); onClicked: main.startRenameDevice(modelData) }
                                OverlayButton { id: removeDeviceAction; objectName: "removeDevice:" + modelData.name; visible: !modelData.this; fontSize: 11; variant: "danger"; text: qsTr("Remove"); onClicked: main.startRemoveDevice(modelData) }
                                Item { visible: modelData.this; Layout.preferredWidth: removeDeviceAction.implicitWidth; Layout.preferredHeight: 1 }
                            }
                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                anchors.leftMargin: 54
                                anchors.rightMargin: 12
                                height: 1
                                color: theme.mid
                                visible: index < main.devices.length - 1
                            }
                        }
                    }
                }

                Label {
                    visible: main.devices.length === 0
                    anchors.centerIn: parent
                    text: qsTr("No devices yet")
                    color: theme.placeholderText
                    font.pixelSize: 13
                }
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
        Shortcut { sequence: "Esc"; enabled: main.addDeviceOpen; onActivated: main.closeAddDevice() }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 40)
            height: Math.min(parent.height - 24, addColumn.implicitHeight + 36)
            radius: 12
            color: theme.window
            border.width: 1
            border.color: theme.mid
            Flickable {
                anchors.fill: parent
                anchors.margins: 18
                contentWidth: width
                contentHeight: addColumn.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                ColumnLayout {
                id: addColumn
                width: parent.width
                spacing: 10
                Label { text: main.joiningResult.length > 0 ? main.joiningResult : qsTr("Add a device"); color: main.joiningResult.length > 0 ? "#6fc28b" : theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold }
                RowLayout {
                    visible: main.invite === null && !main.listen.enabled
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
                        onClicked: { if (!main.listen.enabled) main.temporaryListen = true; main.api.setListen(true, main.temporaryListen) }
                    }
                }
                Label {
                    visible: main.invite === null && main.listen.managed && !main.listen.enabled
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Set by your system configuration")
                    color: theme.placeholderText
                    font.pixelSize: 11
                }
                LabeledField { id: addName; objectName: "addDeviceName"; label: qsTr("Device name (optional)"); visible: main.invite === null; Layout.fillWidth: true }
                OverlayButton {
                    objectName: "showCodeButton"
                    visible: main.invite === null && main.listen.enabled
                    variant: "primary"
                    Layout.alignment: Qt.AlignLeft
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
                    Item {
                        id: qrCanvas
                        objectName: "addDeviceQr"
                        anchors.centerIn: parent
                        property string rows: main.invite !== null && main.api ? main.api.qrMatrix(main.invite.link) : ""
                        property int side: rows.length > 0 ? rows.split("\n").length : 0
                        property int limit: Math.min(280, Math.max(180, main.height - 300))
                        property int cell: side > 0 ? Math.max(1, Math.floor(limit / side)) : 1
                        property var cells: {
                            const out = []
                            const lines = rows.length > 0 ? rows.split("\n") : []
                            for (let y = 0; y < lines.length; ++y) {
                                for (let x = 0; x < lines[y].length; ++x) {
                                    if (lines[y][x] === "1") {
                                        out.push({ "x": x, "y": y })
                                    }
                                }
                            }
                            return out
                        }
                        width: side * cell
                        height: side * cell
                        Repeater {
                            model: qrCanvas.cells
                            Rectangle {
                                required property var modelData
                                x: modelData.x * qrCanvas.cell
                                y: modelData.y * qrCanvas.cell
                                width: qrCanvas.cell
                                height: qrCanvas.cell
                                color: "#141619"
                            }
                        }
                    }
                }
                Label {
                    visible: main.invite !== null
                    Layout.fillWidth: true
                    text: qsTr("Scan it in Tessera on the other phone. On a computer run this while Tessera stays open here:")
                    color: theme.placeholderText
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
                Rectangle {
                    visible: main.invite !== null
                    Layout.fillWidth: true
                    Layout.preferredHeight: commandLabel.implicitHeight + 20
                    radius: 7
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    Label {
                        id: commandLabel
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        text: main.invite !== null ? "tessera pair '" + main.invite.link + "'" : ""
                        color: theme.windowText
                        font.pixelSize: 11
                        font.family: "monospace"
                        wrapMode: Text.WrapAnywhere
                        Accessible.role: Accessible.StaticText
                        Accessible.name: text
                    }
                }
                RowLayout {
                    visible: main.invite !== null
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        objectName: "inviteCountdown"
                        Layout.fillWidth: true
                        text: qsTr("Works once, %1:%2 left").arg(Math.floor(main.countdownSeconds / 60)).arg((main.countdownSeconds % 60 < 10 ? "0" : "") + (main.countdownSeconds % 60))
                        color: main.countdownSeconds <= 0 ? theme.warning : theme.placeholderText
                        font.pixelSize: 12
                    }
                    OverlayButton {
                        objectName: "copyPairingCommand"
                        fontSize: 11
                        text: qsTr("Copy command")
                        onClicked: main.api.copyValue("tessera pair '" + main.invite.link + "'", qsTr("Copied"), Date.now() / 1000 + 15, true)
                    }
                    OverlayButton { objectName: "cancelAddDevice"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
                }
                RowLayout {
                    visible: main.invite === null
                    spacing: 8
                    OverlayButton { objectName: "cancelAddDeviceIdle"; text: qsTr("Cancel"); onClicked: main.closeAddDevice() }
                }
                }
            }
        }
    }

    component TrashView: Item {
        id: trashView
        ColumnLayout {
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(parent.width, 640)
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("Trash"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold; Layout.fillWidth: true }
                OverlayButton { objectName: "emptyTrashButton"; visible: main.trash.length > 0; variant: "danger"; text: qsTr("Empty trash"); onClicked: { main.emptyTrashOpen = true; emptyTrashDialog.open() } }
            }
            Label { visible: main.trash.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Items stay in the trash for 30 days"); color: theme.placeholderText; font.pixelSize: 11 }
            Rectangle {
                visible: main.trash.length > 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(main.trash.length * 56, Math.max(0, trashView.height - 64))
                onHeightChanged: trashList.forceLayout()
                radius: 8
                color: theme.base
                border.width: 1
                border.color: theme.mid
                clip: true
                ListView {
                    id: trashList
                    objectName: "trashList"
                    anchors.fill: parent
                    clip: true
                    spacing: 0
                    model: main.trash
                    delegate: Rectangle {
                        required property var modelData
                        required property int index
                        objectName: "trashRow:" + modelData.title
                        width: trashList.width
                        height: 56
                        color: "transparent"
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 8
                            spacing: 8
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Label { Layout.fillWidth: true; text: modelData.title; color: theme.windowText; font.pixelSize: 13; elide: Text.ElideRight }
                                Label { Layout.fillWidth: true; elide: Text.ElideRight; text: qsTr("Deleted %1").arg(main.timeAgo(modelData.trashed)); color: theme.placeholderText; font.pixelSize: 11 }
                            }
                            OverlayButton { objectName: "restoreTrash:" + modelData.title; fontSize: 11; text: qsTr("Restore"); onClicked: main.restoreTrash(modelData.path) }
                            OverlayButton { objectName: "purgeTrash:" + modelData.title; fontSize: 11; variant: "danger"; text: qsTr("Delete forever"); onClicked: { main.purgePath = modelData.path; purgeDialog.open() } }
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            height: 1
                            color: theme.mid
                            visible: index < main.trash.length - 1
                        }
                    }
                }
            }
        }
        Label {
            visible: main.trash.length === 0
            anchors.centerIn: parent
            text: qsTr("The trash is empty")
            color: theme.placeholderText
            font.pixelSize: 13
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
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(parent.width, 640)
            spacing: 10
            Label { text: qsTr("Password check"); color: theme.windowText; font.pixelSize: 17; font.weight: Font.DemiBold }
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
                    Rectangle {
                        visible: main.health.reused.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: reusedColumn.implicitHeight
                        radius: 8
                        color: theme.base
                        border.width: 1
                        border.color: theme.mid
                        clip: true
                        ColumnLayout {
                            id: reusedColumn
                            width: parent.width
                            spacing: 0
                            Repeater {
                                model: main.health.reused
                                delegate: ColumnLayout {
                                    id: reusedRow
                                    required property var modelData
                                    required property int index
                                    Layout.fillWidth: true
                                    spacing: 0
                                    Item {
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: 44
                                        Row {
                                            anchors.left: parent.left
                                            anchors.leftMargin: 12
                                            anchors.verticalCenter: parent.verticalCenter
                                            spacing: 8
                                            Repeater {
                                                model: reusedRow.modelData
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
                                    Rectangle {
                                        Layout.fillWidth: true
                                        Layout.leftMargin: 12
                                        Layout.rightMargin: 12
                                        Layout.preferredHeight: 1
                                        color: theme.mid
                                        visible: reusedRow.index < main.health.reused.length - 1
                                    }
                                }
                            }
                        }
                    }
                    Label { visible: main.health.weak.length > 0; text: qsTr("Weak passwords"); color: theme.windowText; font.pixelSize: 13; font.weight: Font.DemiBold }
                    Rectangle {
                        visible: main.health.weak.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: weakColumn.implicitHeight
                        radius: 8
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
                                delegate: ColumnLayout {
                                    required property var modelData
                                    required property int index
                                    Layout.fillWidth: true
                                    spacing: 0
                                    Item {
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: 44
                                        Row {
                                            anchors.left: parent.left
                                            anchors.leftMargin: 12
                                            anchors.verticalCenter: parent.verticalCenter
                                            spacing: 8
                                            OverlayButton { objectName: "healthEntry:" + modelData.id; fontSize: 11; variant: "quiet"; text: modelData.title; onClicked: main.openEntryById(modelData.id) }
                                        }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true
                                        Layout.leftMargin: 12
                                        Layout.rightMargin: 12
                                        Layout.preferredHeight: 1
                                        color: theme.mid
                                        visible: index < main.health.weak.length - 1
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    component ToggleSwitch: Rectangle {
        id: toggle
        objectName: "toggle"
        property bool checked: false
        signal toggled()
        function clicked() { toggle.toggled() }
        width: 40
        height: 22
        radius: 11
        color: checked ? theme.highlight : theme.mid
        border.width: 1
        border.color: activeFocus ? theme.windowText : (checked ? theme.highlight : theme.faint)
        Accessible.role: Accessible.CheckBox
        Accessible.name: qsTr("On or off")
        Accessible.checkable: true
        Accessible.checked: checked
        activeFocusOnTab: true
        Keys.onSpacePressed: toggle.toggled()
        Keys.onReturnPressed: toggle.toggled()
        Keys.onEnterPressed: toggle.toggled()
        Rectangle {
            width: 16
            height: 16
            radius: 8
            y: 3
            x: toggle.checked ? toggle.width - width - 3 : 3
            color: toggle.checked ? theme.highlightedText : theme.placeholderText
            Behavior on x { NumberAnimation { duration: 90 } }
        }
        MouseArea {
            anchors.fill: parent
            onClicked: toggle.toggled()
        }
    }

    component SettingsCard: Rectangle {
        id: card
        Layout.fillWidth: true
        Layout.preferredHeight: implicitHeight
        implicitHeight: cardColumn.implicitHeight
        radius: 8
        color: theme.base
        border.width: 1
        border.color: theme.mid
        clip: true
        default property alias content: cardColumn.data
        ColumnLayout {
            id: cardColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: 0
        }
    }

    component SettingsDivider: Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 12
        Layout.rightMargin: 12
        Layout.preferredHeight: 1
        color: theme.mid
    }

    component SettingsRow: RowLayout {
        id: settingsRow
        property string label: ""
        property color labelColor: theme.windowText
        Layout.fillWidth: true
        Layout.leftMargin: 12
        Layout.rightMargin: 12
        Layout.topMargin: 9
        Layout.bottomMargin: 9
        spacing: 12
        Label {
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            Layout.alignment: Qt.AlignVCenter
            text: settingsRow.label
            color: settingsRow.labelColor
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
    }

    component SettingsChoiceRow: ColumnLayout {
        id: choiceRow
        property string label: ""
        property var options: []
        property var currentValue: null
        property string prefix: ""
        property bool numeric: false
        signal picked(var value)
        Layout.fillWidth: true
        Layout.leftMargin: 12
        Layout.rightMargin: 12
        Layout.topMargin: 9
        Layout.bottomMargin: 9
        spacing: 8
        Label {
            Layout.fillWidth: true
            text: choiceRow.label
            color: theme.windowText
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
        Flow {
            id: choicesFlow
            Layout.fillWidth: true
            Layout.preferredHeight: implicitHeight
            spacing: main.width < 980 ? 4 : 6
            Repeater {
                model: choiceRow.options
                delegate: OverlayButton {
                    id: choiceButton
                    required property var modelData
                    readonly property var optionValue: choiceRow.numeric ? modelData : modelData[0]
                    readonly property string optionText: choiceRow.numeric ? String(modelData) : modelData[1]
                    objectName: choiceRow.prefix.length > 0 ? choiceRow.prefix + ":" + optionValue : ""
                    implicitWidth: Math.max(56, contentItem.implicitWidth + 18)
                    fontSize: 11
                    variant: choiceRow.currentValue === optionValue ? "selected" : "normal"
                    text: optionText
                    onClicked: choiceRow.picked(optionValue)
                }
            }
        }
    }

    component SettingsActionRow: OverlayButton {
        id: actionRow
        property string value: ""
        property string trailing: "›"
        Layout.fillWidth: true
        Layout.preferredHeight: 44
        implicitHeight: 44
        padding: 0
        leftPadding: 0
        rightPadding: 0
        topPadding: 0
        bottomPadding: 0
        variant: "quiet"
        background: Rectangle {
            radius: 0
            color: actionRow.activeFocus ? theme.selection : actionRow.hovered ? theme.midlight : "transparent"
        }
        contentItem: Item {
            implicitHeight: 44
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 6
                Label {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 80
                    Layout.alignment: Qt.AlignVCenter
                    text: actionRow.text
                    color: theme.windowText
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }
                Label {
                    Layout.alignment: Qt.AlignVCenter
                    Layout.maximumWidth: Math.max(80, actionRow.width * 0.4)
                    visible: actionRow.value.length > 0
                    text: actionRow.value
                    color: theme.placeholderText
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }
                Label {
                    Layout.alignment: Qt.AlignVCenter
                    visible: actionRow.trailing.length > 0
                    text: actionRow.trailing
                    color: theme.placeholderText
                    font.pixelSize: 15
                }
            }
        }
        Accessible.name: actionRow.text
    }

    component SettingsView: Item {
        id: settingsRoot
        readonly property bool manualShortcut: !main.settings.shortcutManaged && main.settings.shortcutBackend === "manual" && main.settings.shortcut.length > 0
        readonly property bool trayAvailable: main.api && main.api.trayAvailable()
        ScrollView {
            id: settingsScroll
            objectName: "settingsScroll"
            anchors.fill: parent
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AlwaysOn
            ColumnLayout {
                id: settingsColumn
                objectName: "settingsColumn"
                width: Math.min(settingsScroll.availableWidth, 680)
                x: Math.max(0, (settingsScroll.availableWidth - width) / 2)
                spacing: 12

                Label { text: qsTr("General"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold }
                SettingsCard {
                    SettingsRow {
                        label: qsTr("Open Tessera with")
                        Label {
                            objectName: "shortcutValue"
                            Layout.alignment: Qt.AlignVCenter
                            Layout.maximumWidth: 300
                            text: main.recordingShortcut ? (main.recordedShortcut.length > 0 ? main.recordedShortcut : qsTr("Press the keys, Enter to keep, Esc to cancel")) : (main.settings.shortcutManaged ? qsTr("Set by your system configuration") : (main.settings.shortcut && main.settings.shortcut.length > 0 ? main.settings.shortcut : qsTr("No shortcut")))
                            color: main.recordingShortcut ? theme.highlight : (main.settings.shortcutManaged ? theme.warning : theme.windowText)
                            font.pixelSize: 13
                            horizontalAlignment: Text.AlignRight
                            wrapMode: Text.WordWrap
                            elide: Text.ElideRight
                        }
                        OverlayButton {
                            objectName: "shortcutChange"
                            Layout.alignment: Qt.AlignVCenter
                            visible: !main.recordingShortcut && !main.settings.shortcutManaged
                            fontSize: 11
                            text: qsTr("Change")
                            onClicked: { main.recordedShortcut = ""; main.recordingShortcut = true; Qt.callLater(() => shortcutRecorder.forceActiveFocus()) }
                        }
                    }
                    Rectangle {
                        visible: main.recordingShortcut
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.preferredHeight: visible ? 1 : 0
                        color: theme.mid
                    }
                    Flow {
                        visible: main.recordingShortcut
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.bottomMargin: 9
                        spacing: 6
                        OverlayButton {
                            objectName: "shortcutRemove"
                            visible: main.settings.shortcut.length > 0 && !main.settings.shortcutManaged
                            variant: "quiet"
                            fontSize: 11
                            text: qsTr("Remove")
                            onClicked: { main.recordingShortcut = false; main.api.setShortcut("") }
                        }
                        OverlayButton {
                            objectName: "shortcutConfigure"
                            visible: main.settings.shortcutBackend === "portal" && main.settings.shortcut.length > 0 && !main.settings.shortcutManaged
                            fontSize: 11
                            text: qsTr("Desktop shortcut settings")
                            onClicked: { main.recordingShortcut = false; main.api.configureShortcut() }
                        }
                        OverlayButton {
                            objectName: "shortcutCancel"
                            variant: "quiet"
                            fontSize: 11
                            text: qsTr("Cancel")
                            onClicked: main.recordingShortcut = false
                        }
                    }
                    Item {
                        id: shortcutRecorder
                        objectName: "shortcutRecorder"
                        visible: main.recordingShortcut
                        focus: main.recordingShortcut
                        Layout.preferredWidth: 1
                        Layout.preferredHeight: 1
                        Keys.onPressed: function(event) { main.settingsShortcutKeys(event) }
                    }
                    SettingsDivider { visible: settingsRoot.manualShortcut }
                    SettingsRow {
                        visible: settingsRoot.manualShortcut
                        label: qsTr("No global shortcut service here. Bind a key to this command in your desktop settings:")
                        Label {
                            objectName: "shortcutCommand"
                            Layout.alignment: Qt.AlignVCenter
                            Layout.maximumWidth: 180
                            text: "tessera-desktop"
                            color: theme.windowText
                            font.pixelSize: 12
                            font.family: "monospace"
                            elide: Text.ElideRight
                        }
                        OverlayButton {
                            objectName: "copyShortcutCommand"
                            Layout.alignment: Qt.AlignVCenter
                            fontSize: 11
                            text: qsTr("Copy")
                            onClicked: main.copy("tessera-desktop", qsTr("Command copied"))
                        }
                    }
                    SettingsDivider {}
                    SettingsRow {
                        label: main.settings.autostartManaged ? qsTr("Start at login: set by your system configuration") : qsTr("Start at login")
                        ToggleSwitch {
                            objectName: "autostartToggle"
                            Layout.alignment: Qt.AlignVCenter
                            enabled: !main.settings.autostartManaged
                            checked: main.settings.autostart
                            onToggled: main.api.setAutostart(!main.settings.autostart)
                        }
                    }
                    SettingsDivider { visible: settingsRoot.trayAvailable }
                    SettingsRow {
                        visible: settingsRoot.trayAvailable
                        label: qsTr("Show icon in the tray")
                        ToggleSwitch {
                            objectName: "trayIconToggle"
                            Layout.alignment: Qt.AlignVCenter
                            checked: main.settings.trayIcon
                            onToggled: main.api.setTrayIcon(!main.settings.trayIcon)
                        }
                    }
                    SettingsDivider {}
                    SettingsActionRow {
                        id: languagePicker
                        objectName: "languagePicker"
                        text: qsTr("Language")
                        value: main.currentLanguageLabel()
                        trailing: "▾"
                        onClicked: languageMenu.popup(languagePicker)
                    }
                    SettingsDivider {}
                    SettingsActionRow {
                        objectName: "settingsQuit"
                        text: qsTr("Quit Tessera")
                        trailing: ""
                        onClicked: main.api.quitApp()
                    }
                }

                Label { text: qsTr("Security"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                SettingsCard {
                    SettingsChoiceRow {
                        label: qsTr("Lock after")
                        options: main.lockChoices
                        currentValue: main.settings.lockAfter
                        prefix: "lockAfter"
                        onPicked: value => main.api.setLockAfter(value)
                    }
                    SettingsDivider {}
                    SettingsRow {
                        label: qsTr("Lock when the screen locks or the computer sleeps")
                        ToggleSwitch {
                            objectName: "lockOnScreenLockToggle"
                            Layout.alignment: Qt.AlignVCenter
                            checked: main.settings.lockOnScreenLock
                            onToggled: main.api.setLockOnScreenLock(!main.settings.lockOnScreenLock)
                        }
                    }
                    SettingsDivider {}
                    SettingsChoiceRow {
                        label: qsTr("Clear copied passwords after")
                        options: main.clipboardChoices
                        currentValue: main.settings.clipboardSeconds
                        prefix: "clipboard"
                        onPicked: value => main.api.setClipboardSeconds(value)
                    }
                    SettingsDivider {}
                    SettingsActionRow {
                        objectName: "changePasswordButton"
                        text: qsTr("Change master password")
                        onClicked: { main.changePasswordOpen = true; changePasswordDialog.open() }
                    }
                }

                Label { text: qsTr("Sync and devices"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                SettingsCard {
                    SettingsRow {
                        label: main.statusSummary()
                        labelColor: main.status.syncError ? theme.danger : theme.placeholderText
                    }
                    SettingsDivider {}
                    SettingsRow {
                        label: main.listen.managed ? qsTr("Let other devices connect to this computer: set by your system configuration") : qsTr("Let other devices connect to this computer")
                        ToggleSwitch {
                            objectName: "listenToggle"
                            Layout.alignment: Qt.AlignVCenter
                            enabled: !main.listen.managed
                            checked: main.listen.enabled
                            onToggled: main.api.setListen(!main.listen.enabled, false)
                        }
                    }
                }

                Label { text: qsTr("Appearance"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                SettingsCard {
                    SettingsChoiceRow {
                        label: qsTr("Theme")
                        options: main.themeChoices
                        currentValue: main.settings.theme || "system"
                        prefix: "theme"
                        onPicked: value => main.api.setTheme(value)
                    }
                    SettingsDivider {}
                    SettingsRow {
                        label: qsTr("Website icons")
                        ToggleSwitch {
                            objectName: "websiteIconsToggle"
                            Layout.alignment: Qt.AlignVCenter
                            checked: main.settings.websiteIcons
                            onToggled: main.api.setWebsiteIcons(!main.settings.websiteIcons)
                        }
                    }
                }

                Label { text: qsTr("Passwords"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                SettingsCard {
                    SettingsChoiceRow {
                        label: qsTr("Generator style")
                        options: main.generatorStyles
                        currentValue: main.settings.generatorStyle
                        prefix: "generatorStyle"
                        onPicked: value => main.api.setGenerator(value, main.settings.generatorLength)
                    }
                    SettingsDivider {}
                    SettingsChoiceRow {
                        label: qsTr("Length")
                        options: main.generatorLengthOptions()
                        currentValue: main.settings.generatorLength
                        prefix: "generatorLength"
                        numeric: true
                        onPicked: value => main.api.setGenerator(main.settings.generatorStyle, value)
                    }
                }

                Label { text: qsTr("Backup"); color: theme.windowText; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                SettingsCard {
                    SettingsActionRow {
                        objectName: "backupOpen"
                        text: qsTr("Import and export")
                        onClicked: main.selectSection("importExport")
                    }
                }
                Item { Layout.preferredHeight: 8 }
            }
        }
        Menu {
            id: languageMenu
            objectName: "languageMenu"
            MenuItem { objectName: "language:system"; text: qsTr("System default"); checkable: true; checked: (main.settings.language || "system") === "system"; onTriggered: main.api.setLanguage("system") }
            MenuItem { objectName: "language:en"; text: "English"; checkable: true; checked: (main.settings.language || "system") === "en"; onTriggered: main.api.setLanguage("en") }
            MenuItem { objectName: "language:de"; text: "Deutsch"; checkable: true; checked: (main.settings.language || "system") === "de"; onTriggered: main.api.setLanguage("de") }
            MenuItem { objectName: "language:es"; text: "Español"; checkable: true; checked: (main.settings.language || "system") === "es"; onTriggered: main.api.setLanguage("es") }
            MenuItem { objectName: "language:fr"; text: "Français"; checkable: true; checked: (main.settings.language || "system") === "fr"; onTriggered: main.api.setLanguage("fr") }
            MenuItem { objectName: "language:it"; text: "Italiano"; checkable: true; checked: (main.settings.language || "system") === "it"; onTriggered: main.api.setLanguage("it") }
            MenuItem { objectName: "language:ja"; text: "日本語"; checkable: true; checked: (main.settings.language || "system") === "ja"; onTriggered: main.api.setLanguage("ja") }
            MenuItem { objectName: "language:pl"; text: "Polski"; checkable: true; checked: (main.settings.language || "system") === "pl"; onTriggered: main.api.setLanguage("pl") }
            MenuItem { objectName: "language:pt_BR"; text: "Português (Brasil)"; checkable: true; checked: (main.settings.language || "system") === "pt_BR"; onTriggered: main.api.setLanguage("pt_BR") }
            MenuItem { objectName: "language:ru"; text: "Русский"; checkable: true; checked: (main.settings.language || "system") === "ru"; onTriggered: main.api.setLanguage("ru") }
        }
    }

    function generatorLengthOptions() {
        const info = generatorLengths[settings.generatorStyle] || { "from": 8, "to": 32, "initial": 20 }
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
        if (status.hidden && status.hiddenStatus) {
            if (status.hiddenStatus.waitingForDevices) {
                return qsTr("Deniability is weaker: not every device understands the hidden space yet")
            }
            if (status.hiddenStatus.weakerDeniability) {
                return qsTr("Deniability is weaker: the hidden space is larger than its target")
            }
        }
        if (status.recovery) {
            return qsTr("Recovery needed")
        }
        if (status.newerFormat === true) {
            return qsTr("Synced · Update ›")
        }
        if (status.lastSync) {
            return qsTr("Synced · %1").arg(Groups.ago(Math.max(0, Math.floor(((status.now || Date.now()) - status.lastSync) / 1000))))
        }
        return qsTr("Not synced yet")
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

    function chooseRows(query) {
        const order = chooseOrder()
        let inside = order.inside
        let others = order.others
        if (query && query.trim().length > 0) {
            const rank = (candidates) => rankSearch(candidates, query)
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
        objectName: "changePasswordDialog"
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
            OverlayButton { objectName: "changeHiddenToggle"; variant: "quiet"; flush: true; Layout.alignment: Qt.AlignLeft; text: qsTr("Create a hidden space"); onClicked: main.changeHiddenOpen = !main.changeHiddenOpen }
            Label { objectName: "changeKeepHint"; visible: main.changeHiddenOpen && changeNew.text.length === 0 && changeRepeat.text.length === 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: qsTr("Leave the new password empty to keep the current one."); color: theme.placeholderText; font.pixelSize: 12 }
            LabeledField { visible: main.changeHiddenOpen; id: changeHidden; objectName: "changeHidden"; label: qsTr("Hidden password (at least 8 characters)"); secret: true }
            LabeledField { visible: main.changeHiddenOpen; id: changeHiddenRepeat; objectName: "changeHiddenRepeat"; label: qsTr("Repeat the hidden password"); secret: true }
            Label { objectName: "changePasswordThrottle"; visible: main.throttleSeconds > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleMessage; color: theme.danger; font.pixelSize: 12 }
        }
        standardButtons: Dialog.Ok | Dialog.Cancel
        onOpened: { const ok = standardButton(Dialog.Ok); if (ok) ok.enabled = main.throttleSeconds === 0 }
        onAccepted: { if (main.throttleSeconds === 0) main.api.changePassword(changeCurrent.text, changeNew.text, changeRepeat.text, main.changeHiddenOpen ? changeHidden.text : "", main.changeHiddenOpen ? changeHiddenRepeat.text : "") }
        onClosed: { main.changePasswordOpen = false; main.changeHiddenOpen = false; changeCurrent.text = ""; changeNew.text = ""; changeRepeat.text = ""; changeHidden.text = ""; changeHiddenRepeat.text = "" }
    }


    Dialog {
        id: recoverDialog
        visible: main.recoverOpen
        title: qsTr("Recover changes")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 420
        contentItem: ColumnLayout {
            spacing: 10
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("The master password was changed on two devices at the same moment. Some changes on this computer were saved under the other password. Enter it once to bring them back.")
                color: theme.windowText
                font.pixelSize: 12
            }
            LabeledField { id: recoverPassword; objectName: "recoverPassword"; label: qsTr("The other master password"); secret: true }
            Label { objectName: "recoverErrorText"; visible: text.length > 0; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: main.throttleSeconds > 0 ? main.throttleMessage : main.recoverError; color: theme.danger; font.pixelSize: 12 }
            RowLayout {
                spacing: 8
                Item { Layout.fillWidth: true }
                OverlayButton { objectName: "recoverLater"; text: qsTr("Later"); onClicked: { main.recoverOpen = false; recoverPassword.text = "" } }
                OverlayButton { objectName: "recoverSubmit"; variant: "primary"; enabled: recoverPassword.text.length > 0 && main.throttleSeconds === 0; text: qsTr("Recover"); onClicked: main.submitRecovery() }
            }
        }
        onClosed: { main.recoverOpen = false; recoverPassword.text = ""; main.recoverError = "" }
    }

    Dialog {
        id: newerFormatDialog
        objectName: "newerFormatDialog"
        visible: main.newerFormatOpen
        title: qsTr("Update Tessera")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 380
        contentItem: ColumnLayout {
            spacing: 10
            Label {
                objectName: "newerFormatHelp"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Another device has a newer version, so some things are hidden here.")
                color: theme.windowText
                font.pixelSize: 12
            }
            RowLayout {
                spacing: 8
                Item { Layout.fillWidth: true }
                OverlayButton { objectName: "newerFormatLater"; text: qsTr("Not now"); onClicked: main.newerFormatOpen = false }
                OverlayButton { objectName: "newerFormatUpdate"; variant: "primary"; text: qsTr("Update"); onClicked: { main.newerFormatOpen = false; main.api.openUrl(main.updateUrl) } }
            }
        }
        onClosed: main.newerFormatOpen = false
    }

    Dialog {
        id: duplicateDialog
        visible: main.duplicateOpen
        title: qsTr("This entry already exists")
        modal: true
        x: Math.round((main.width - width) / 2)
        y: Math.round((main.height - height) / 2)
        width: 380
        contentItem: ColumnLayout {
            spacing: 10
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: main.duplicateMessage.length > 0 ? main.duplicateMessage : qsTr("An entry with these values already exists in the vault.")
                color: theme.windowText
                font.pixelSize: 12
            }
            RowLayout {
                spacing: 8
                Item { Layout.fillWidth: true }
                OverlayButton { objectName: "duplicateKeepEditing"; text: qsTr("Keep editing"); onClicked: { main.duplicateOpen = false } }
                OverlayButton { objectName: "duplicateOpenSaved"; variant: "primary"; text: qsTr("Open saved"); onClicked: main.openDuplicateSaved() }
            }
        }
        onClosed: main.duplicateOpen = false
    }

    AppDialog {
        id: deleteConfirmDialog
        objectName: "deleteConfirmDialog"
        visible: main.deleteConfirmOpen
        title: main.deleteConfirmPaths.length === 1 ? qsTr("Move this entry to the trash?") : qsTr("Move %1 entries to the trash?").arg(main.deleteConfirmPaths.length)
        message: qsTr("Restorable for 30 days")
        acceptText: qsTr("Move to trash")
        acceptVariant: "danger"
        rejectText: qsTr("Cancel")
        acceptObjectName: "deleteConfirmAccept"
        rejectObjectName: "deleteConfirmCancel"
        onAccepted: main.confirmDeleteSelected()
        onRejected: main.deleteConfirmOpen = false
        onClosed: main.deleteConfirmOpen = false
    }

    GroupDeleteDialog {
        id: groupDeleteDialog
        objectName: "groupDeleteDialog"
        onConfirmed: (name, trash, destination) => main.api.deleteGroup(name, main.targetJson(trash, destination))
    }
}
