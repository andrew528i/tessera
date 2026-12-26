import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import "Groups.js" as Groups
import "Theme.js" as ThemeJs
import "Versions.js" as Versions
import "Keys.js" as Shown

Window {
    id: main
    objectName: "mainWindow"
    width: wantedWidth
    height: wantedHeight
    flags: Qt.Window | Qt.CustomizeWindowHint | Qt.WindowTitleHint | Qt.WindowSystemMenuHint | Qt.WindowMinimizeButtonHint | Qt.WindowCloseButtonHint | (Qt.platform.os === "windows" ? Qt.MSWindowsFixedSizeDialogHint : 0)
    visible: api ? api.mainVisible && ready : false
    title: qsTr("Tessera")
    color: theme.window
    property var api: null
    property string section: "passwords"
    property var settings: ({})
    property var status: ({})
    property var entries: []
    property var groupPaths: []
    readonly property var grouped: Groups.buildGroups(entries, groupPaths, ungrouped)
    property var siteIcons: ({})
    property int iconRevision: 0
    property bool entriesLoaded: false
    property var currentGroup: ""
    property string searchText: ""
    property string selectedPath: ""
    property var selectedPaths: []
    property var detailsEntry: ({})
    property var detailsFields: []
    property var detailsAttachments: []
    property bool detailsLoading: false
    property bool detailsLoaded: false
    property string detailsError: ""
    property var detailsTotp: ""
    property double detailsExpires: 0
    property int detailsPeriod: 30
    property string detailsTab: "details"
    property var historyVersions: []
    property string historyError: ""
    property string shownLanguage: ""
    property var devices: []
    property bool devicesLoaded: false
    property bool devicesFailed: false
    property bool listenLoaded: false
    property bool listenFailed: false
    property var trash: []
    property var health: ({ "reused": [], "weak": [] })
    property var screenLoading: ({})
    property var screenLoaded: ({})
    property var screenErrors: ({})
    readonly property bool trashLoading: screenLoading["trash"] === true
    readonly property bool healthLoading: screenLoading["health"] === true
    function setScreenLoading(name, loading) {
        const next = Object.assign({}, screenLoading)
        next[name] = loading
        screenLoading = next
        if (loading) {
            const errors = Object.assign({}, screenErrors)
            delete errors[name]
            screenErrors = errors
        }
    }
    function setScreenError(name, message) {
        const errors = Object.assign({}, screenErrors)
        errors[name] = message
        screenErrors = errors
        setScreenLoading(name, false)
    }
    function setScreenLoaded(name) {
        const loaded = Object.assign({}, screenLoaded)
        loaded[name] = true
        screenLoaded = loaded
        const errors = Object.assign({}, screenErrors)
        delete errors[name]
        screenErrors = errors
    }
    property var listen: ({ "enabled": false, "managed": false, "address": "", "port": 7700 })
    property var invite: null
    property var baselineDevices: []
    property string joiningResult: ""
    property string joinedFingerprint: ""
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
    property string undoMessage: ""
    property double clock: Date.now()
    readonly property double now: status.now ? Number(status.now) : clock
    property bool taskPending: false
    property bool taskUndo: false
    property bool messageError: false
    property double messageUntil: 0
    property string welcomeMode: "choices"
    property bool welcomeImport: false
    onSelectedPathChanged: {
        if (selectedPath.length === 0) {
            detailsEntry = ({})
            detailsFields = []
            detailsAttachments = []
            detailsTotp = ""
            detailsExpires = 0
            detailsLoading = false
            detailsLoaded = false
            detailsError = ""
            detailsTab = "details"
            historyVersions = []
            historyError = ""
        }
    }
    property string dialogName: ""
    property string renameDeviceFingerprint: ""
    property bool renameDeviceOpen: false
    property string removeDeviceFingerprint: ""
    property string removeDeviceName: ""
    property bool removeDeviceOpen: false
    property bool emptyTrashOpen: false
    property string purgePath: ""
    property bool purgeOpen: false
    property bool changePasswordOpen: false
    property bool changePasswordWrongCurrent: false
    property bool recordingShortcut: false
    property string recordedShortcut: ""
    onRecordingShortcutChanged: if (api) { api.grabShortcutKeys(recordingShortcut) }
    onActiveChanged: {
        if (!active) {
            recordingShortcut = false
        } else if (opened) {
            main.api.requestStatus()
        }
    }
    onVisibleChanged: {
        if (!visible) {
            recordingShortcut = false
        }
    }
    onVisibilityChanged: if (main.visibility === Window.Maximized || main.visibility === Window.FullScreen) Qt.callLater(showNormal)
    property string lastError: ""
    property bool throttled: false
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property var nextRequest: null
    property bool recoverOpen: false
    property string recoverError: ""
    property bool newerFormatOpen: false
    property bool deleteConfirmOpen: false
    property var deleteConfirmPaths: []
    readonly property string updateUrl: "https://andrew528i.github.io/tessera/"
    property bool duplicateOpen: false
    property string duplicatePath: ""
    property string duplicateMessage: ""
    property bool wizardBusy: false
    property var join: ({})
    property var guest: null
    property var camera: ({ "present": false, "sources": [], "current": "", "live": false, "trouble": "" })
    signal cameraCodeRead(string text)
    signal joinLinkAnswered(var data)
    signal guestAnswered(string error)

    function cameraOpening() {
        camera = Object.assign({}, camera, { "live": false, "trouble": "" })
    }

    function dropGuest() {
        if (guest !== null) {
            api.guestStop()
            guest = null
        }
    }
    property var totpOffer: null
    property string pendingImportPath: ""
    property bool pendingEditorReload: false
    property bool wasUnlocked: false
    property bool loading: false
    property bool locked: false
    property string form: "locked"
    readonly property bool setup: form === "setup"
    readonly property bool panelsUnknown: Screen.desktopAvailableWidth === Screen.width && Screen.desktopAvailableHeight === Screen.height
    readonly property int roomWidth: roomOf(Screen.desktopAvailableWidth, panelsUnknown, 1080)
    readonly property int roomHeight: roomOf(Screen.desktopAvailableHeight, panelsUnknown, 720)
    readonly property int wantedWidth: Math.min(roomWidth, setup ? 880 : form === "locked" ? unlock.formWidth + 2 * theme.windowMargin : 1080)
    readonly property int wantedHeight: Math.min(roomHeight, setup ? welcome.wantedHeight : form === "locked" ? Math.ceil(unlock.contentHeight) + 2 * theme.windowMargin : 720)
    onWantedWidthChanged: Qt.callLater(fit)
    onWantedHeightChanged: Qt.callLater(fit)
    onFormChanged: Qt.callLater(fit)
    Timer { id: setupStepTimer; interval: 500 }
    onSetupChanged: if (setup && api) { api.loadListen() }
    function beginSetupStep() { setupStepTimer.restart() }
    function onScreen(wanted, size, start, room) {
        return Math.max(start, Math.min(wanted, start + room - size))
    }
    function centred(start, size, wanted) {
        return start + Math.trunc((size - wanted) / 2)
    }
    function fit() {
        const sameStep = setup && width === wantedWidth && !setupStepTimer.running
        if (sameStep && welcome.fits) {
            return
        }
        if (width !== wantedWidth || height !== wantedHeight || maximumWidth !== wantedWidth || maximumHeight !== wantedHeight) {
            const left = onScreen(centred(x, width, wantedWidth), wantedWidth, Screen.virtualX, Screen.width)
            const top = sameStep ? y : onScreen(centred(y, height, wantedHeight), wantedHeight, Screen.virtualY, Screen.height)
            minimumWidth = 0
            minimumHeight = 0
            maximumWidth = wantedWidth
            maximumHeight = wantedHeight
            if (visible) {
                setGeometry(left, top, wantedWidth, wantedHeight)
            } else {
                width = wantedWidth
                height = wantedHeight
            }
            minimumWidth = wantedWidth
            minimumHeight = wantedHeight
        }
        if (windowContent.opacity === 0) {
            reshapeTimer.restart()
        }
    }
    property bool ready: false
    property bool sized: false
    Timer { id: readyTimer; interval: 1500; running: !main.ready && !!main.api && main.api.mainVisible; onTriggered: main.ready = true }
    onLockedChanged: {
        if (visible) {
            contentFade.stop()
            windowContent.opacity = 0
        }
    }
    Timer { id: reshapeTimer; interval: 120; onTriggered: main.reshaped() }
    NumberAnimation { id: contentFade; target: windowContent; property: "opacity"; to: 1; duration: theme.motionQuick; easing.type: Easing.OutCubic }
    function reshaped() {
        if (theme.reducedMotion) {
            windowContent.opacity = 1
        } else {
            contentFade.restart()
        }
    }
    signal unlockedNow()
    signal secretsForgotten()
    signal historyReloaded()
    property string pendingShowPath: ""
    property string savedPath: ""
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
    readonly property var sidebarSections: ["passwords", "devices", "trash", "settings"]
    readonly property var toolSections: ["health", "activity", "importExport"]
    readonly property string sidebarSection: toolSections.indexOf(section) >= 0 ? "settings" : section

    function sectionTitle(name) {
        return sectionNames.find(section => section[0] === name)[1]
    }

    function sectionKeys(name) {
        return shortcuts.sections[sectionNames.findIndex(section => section[0] === name)] || ""
    }

    function backToSettings() {
        const from = section
        selectSection("settings")
        settingsPage.focusTool(from)
    }

    TesseraPalette { id: theme }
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

    Connections {
        target: main.api
        ignoreUnknownSignals: true
        function onSettingsChanged() { main.reloadSettings() }
        function onStatusChanged() { main.reloadStatus() }
        function onUndoAvailableChanged() { main.undoMessage = main.api.undoAvailable ? main.messageText : "" }
        function onWebsiteIconReady(site, icon, quality) { main.setWebsiteIcon(site, icon, quality) }
        function onImportOnboarding() { main.section = "importExport"; importExportPage.view.startOnboarding() }
        function onImportRowReady(details) { main.setImportRowDetails(JSON.parse(details)) }
        function onPasswordChecked(ok, message) { main.setPasswordChecked(ok, message) }
        function onMainSectionChanged() { if (main.api && main.section !== main.api.mainSection) main.section = main.api.mainSection }
        function onMainShown() { main.present() }
        function onOpenEntryRequested(path) { main.showEntry(path) }
        function onScreenFailed(screen) { main.handleScreenFailed(screen) }
        function onChangePasswordDone() { main.changePasswordFinished() }
        function onChangePasswordWrongCurrent() { main.changePasswordWrongCurrent = true }
        function onSearchReady() {
            main.searchRevision++
            main.pruneSelection()
        }
    }

    Connections {
        target: main.activeFocusItem
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            const hidden = main.activeFocusItem
            if (!hidden || hidden.visible) {
                return
            }
            for (let item = hidden; item; item = item.parent) {
                if (item === focusHome.Overlay.overlay) {
                    for (let focused = hidden; focused && !focused.visible; focused = main.activeFocusItem) {
                        focused.focus = false
                        if (main.activeFocusItem === focused) {
                            return
                        }
                    }
                    return
                }
            }
            main.focusLeft = hidden
            focusHome.forceActiveFocus()
        }
    }

    Connections {
        target: typeof Qt.styleHints !== "undefined" ? Qt.styleHints : null
        ignoreUnknownSignals: true
        function onColorSchemeChanged() { main.applyTheme() }
    }

    Connections {
        target: main.api
        ignoreUnknownSignals: true
        function onSystemSchemeChanged() { main.applyTheme() }
    }

    Timer {
        interval: 30000
        repeat: true
        triggeredOnStart: true
        running: main.visible
        onTriggered: main.clock = Date.now()
    }

    function roomOf(available, unknown, fallback) {
        return available > 0 ? available - 2 * theme.spaceHuge - (unknown ? theme.panelRoom : 0) : fallback
    }

    function present() {
        if (main.visibility === Window.Minimized) {
            main.hide()
        }
        main.show()
        main.raise()
        main.requestActivate()
    }

    Component.onCompleted: {
        if (main.api) {
            main.section = main.api.mainSection
        }
        reloadSettings()
        reloadStatus()
        fit()
        x = Screen.virtualX + Math.round((Screen.desktopAvailableWidth - width) / 2)
        y = Screen.virtualY + Math.round((Screen.desktopAvailableHeight - height) / 2)
    }

    onClosing: function(close) {
        close.accepted = false
        if (main.addDeviceOpen) main.closeAddDevice()
        main.api.closeMain()
        if ((!main.api.trayAvailable() || !main.settings.trayIcon) && !main.settings.backgroundNotified) {
            main.api.notify(qsTr("Tessera keeps running in the background. Open it with the shortcut or from the application menu."))
            main.api.markBackgroundNotified()
        }
    }

    onSectionChanged: {
        recordingShortcut = false
        openSection(section)
        openPendingImport()
        Qt.callLater(holdKeyboard)
    }

    function systemDarkNow() {
        if (api && api.systemScheme) {
            return api.systemScheme === "dark"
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
        const language = settings.language || "system"
        const switched = shownLanguage.length > 0 && shownLanguage !== language
        shownLanguage = language
        if (switched && selectedPath.length > 0 && !editing && !creatingEntry && section === "passwords") {
            api.loadDetails(selectedPath, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
            if (detailsTab === "history") {
                api.loadHistory(selectedPath)
            }
        }
        if (status.known === undefined) {
            reloadStatus()
        }
    }

    function reloadStatus() {
        if (!api) {
            return
        }
        status = JSON.parse(api.statusJson())
        if (status.known === true) {
            locked = !!status.vault && status.unlocked !== true
            form = !status.vault ? "setup" : locked ? "locked" : "list"
            if (!sized) {
                sized = true
                fit()
                ready = true
            }
        }
        if (status.unreachable === true) {
            locked = true
            form = "locked"
            sized = true
            ready = true
        }
        const unlocked = !!(status.known && status.vault && status.unlocked)
        if (unlocked && !wasUnlocked) {
            lastError = ""
            if (editing || creatingEntry) {
                unlockedNow()
            }
            openSection(section)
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
            api.loadListen()
        } else if (name === "trash") {
            api.loadTrash()
        } else if (name === "health") {
            api.loadHealth()
        } else if (name === "activity") {
            journalPage.view.startLoading()
            api.loadActivity()
        } else if (name === "settings") {
            if (listenFailed || !listenLoaded) {
                refreshListen()
            } else {
                api.loadListen()
            }
        } else if (name === "importExport") {
            reloadSources()
        } else if (name === "passwords") {
            refreshDevicesIfJoining()
        }
    }

    function setActivity(list, device) {
        journalPage.view.setItems(list, device)
    }

    function setUndoPreview(id, preview) {
        journalPage.view.setUndoPreview(id, preview)
        importExportPage.view.setUndoPreview(id, preview)
    }

    function setImportUndone(id) {
        importExportPage.view.setImportUndone(id)
    }

    function activityFailed(id, message) {
        const journal = journalPage.view.setFailed(id, message)
        const result = importExportPage.view.setActivityFailed(id, message)
        return journal || result
    }

    function showImportSources() {
        selectSection("importExport")
        importExportPage.view.chooseSource()
    }

    function setImportPreview(preview, request) {
        importExportPage.view.setPreview(preview, request)
    }

    function setImportReport(report, request) {
        importExportPage.view.setReport(report, request)
    }

    function importFailed(message, kind, request) {
        wizardBusy = false
        lastError = ""
        importExportPage.view.openFailed(message, kind, request)
    }

    function exportFinished(message, request) {
        importExportPage.view.finishExport(message, request)
    }

    function exportFailed(message, kind, request) {
        wizardBusy = false
        lastError = ""
        importExportPage.view.exportFailed(message, kind, request)
    }

    function setFileChosen(request, path, error) {
        if (request === welcome.fileRequest) {
            welcome.setFileChosen(path, error)
            return
        }
        importExportPage.view.setFileChosen(request, path, error)
    }

    function showMessage(text, error) {
        if (error && taskPending) {
            taskPending = false
            refreshDetails()
        }
        messageText = text || ""
        messageError = !!error
        messageUntil = Date.now() + 6000
        if (messageBar.hovered) {
            messageTimer.stop()
        } else {
            messageTimer.restart()
        }
    }

    function markTask(path, revision, line, done, label) {
        taskPending = true
        api.markTask(path, revision, line, done, label)
    }

    function refreshDetails() {
        api.loadDetails(selectedPath, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
    }

    function mutationFinished(message) {
        showMessage(message, false)
        taskUndo = taskPending
        if (taskPending) {
            taskPending = false
            refreshDetails()
            return
        }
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
        pendingEditorOptions = ({})
        pendingEditorTotp = ""
        detailsEntry = ({})
        detailsFields = []
        detailsAttachments = []
        detailsTotp = ""
        detailsExpires = 0
        detailsLoaded = false
        detailsLoading = false
        detailsError = ""
        selectedPath = ""
        selectedPaths = []
        entries = []
        groupPaths = []
        entriesLoaded = false
        historyVersions = []
        historyError = ""
        devices = []
        devicesLoaded = false
        devicesFailed = false
        listenLoaded = false
        listenFailed = false
        trash = []
        health = ({ "reused": [], "weak": [] })
        screenLoading = ({})
        screenLoaded = ({})
        screenErrors = ({})
        pendingGroupSelect = ""
        groupDialogOpen = false
        listen = ({ "enabled": false, "managed": false, "address": "", "port": 7700 })
        invite = null
        pendingImportPath = ""
        pendingShowPath = ""
        savedPath = ""
        generating = false
        searchText = ""
        currentGroup = ""
        chooseEntriesOpen = false
        chooseTicked = ({})
        deleteConfirmOpen = false
        deleteConfirmPaths = []
        purgePath = ""
        emptyTrashOpen = false
        renameDeviceOpen = false
        removeDeviceOpen = false
        newerFormatOpen = false
        duplicateOpen = false
        totpOffer = null
        if (totpOfferDialog.opened) {
            totpOfferDialog.close()
        }
        recoverOpen = false
        recoverError = ""
        recoverDialog.password = ""
        changePasswordOpen = false
        changePasswordWrongCurrent = false
        if (changePasswordDialog) {
            changePasswordDialog.resetForm()
        }
        unlock.clearPassword()
        welcome.clearPasswords()
        importExportPage.view.reset()
        journalPage.view.reset()
        lastError = ""
        messageText = ""
        messageUntil = 0
        taskPending = false
        if (addDeviceOpen) {
            addDeviceOpen = false
            temporaryListen = false
            invite = null
            guest = null
            joiningResult = ""
            pollTimer.stop()
            countdownTimer.stop()
            showMessage(qsTr("The vault locked, so other devices can no longer connect."), true)
        }
        secretsForgotten()
    }

    function selectSection(name) {
        const same = section === name
        section = name
        lastError = ""
        if (!same) {
            if (name !== "importExport") {
                importExportPage.view.reset()
            }
            if (name !== "activity") {
                journalPage.view.cancelUndo()
            }
        }
        api.openMain(name)
        if (same) {
            openSection(name)
        }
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
        importExportPage.view.openFile(path)
    }

    function setEntries(list, groups) {
        siteIcons = ({})
        entries = list.map(entry => Object.assign({ "tags": "", "sites": "", "iconQuality": 0 }, entry))
        groupPaths = groups !== undefined && groups !== null ? groups : []
        entriesLoaded = true
        const built = grouped
        if (pendingGroupSelect.length > 0 && built.groups.indexOf(pendingGroupSelect) >= 0) {
            currentGroup = pendingGroupSelect
            pendingGroupSelect = ""
        }
        if (currentGroup && currentGroup !== ungrouped && built.groups.indexOf(currentGroup) < 0) {
            currentGroup = ""
        }
        if (detailsEntry.path) {
            const fresh = entries.find(entry => entry.path === detailsEntry.path)
            if (fresh) {
                const changed = detailsLoaded && fresh.modified !== detailsEntry.modified
                detailsEntry = Object.assign({}, detailsEntry, fresh)
                if (changed) {
                    refreshDetails()
                    if (detailsTab === "history") {
                        api.loadHistory(selectedPath)
                    }
                }
            } else if (!editing && pendingShowPath !== detailsEntry.path) {
                selectedPath = ""
            }
        }
        const saved = savedPath.length > 0 && !!itemById(savedPath).path ? savedPath : ""
        if (saved.length > 0) {
            savedPath = ""
            if (!filtered().some(entry => entry.path === saved)) {
                searchText = ""
                currentGroup = ""
            }
            passwords.showEntryClear(filtered().findIndex(entry => entry.path === saved))
        }
        if (currentGroup.length > 0 || searchText.trim().length > 0) {
            pruneSelection()
        }
        if (pendingShowPath.length > 0 && itemById(pendingShowPath).path) {
            const path = pendingShowPath
            pendingShowPath = ""
            selectEntry(path)
        } else if (entries.length === 1 && selectedPath.length === 0 && selectedPaths.length === 0 && !editing && !creatingEntry && filtered().length === 1) {
            selectEntry(entries[0].path)
        }
    }

    function searchCandidates(list) {
        return list.map(entry => ({
            "path": entry.path || "",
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
        const ranked = (_ => api.searchEntries(JSON.stringify(searchCandidates(list)), query))(searchRevision)
        return typeof ranked === "string" ? JSON.parse(ranked) : ranked
    }

    function filtered() {
        const searching = searchText.trim().length > 0
        return Groups.filterEntries(entries, searchText, (candidates, query) => rankSearch(candidates, query), searching ? "" : currentGroup, ungrouped, "")
    }

    function searchBusy() {
        return searchText.trim().length > 0 && !!api && !!api.searchBusy && api.searchBusy()
    }

    function pruneSelection() {
        if (!api) {
            return
        }
        const visible = filtered()
        if (searchBusy()) {
            return
        }
        if (selectedPath.length > 0 && !visible.some(entry => entry.path === selectedPath)) {
            selectedPath = ""
        }
        if (selectedPaths.length > 0) {
            const kept = selectedPaths.filter(path => visible.some(entry => entry.path === path))
            if (kept.length !== selectedPaths.length) {
                selectedPaths = kept
            }
        }
    }

    onSearchTextChanged: pruneSelection()
    onCurrentGroupChanged: pruneSelection()

    function groupList() {
        return grouped.groups
    }

    function selectEntry(path) {
        selectedPath = path
        detailsEntry = entries.find(entry => entry.path === path) || ({})
        detailsTab = "details"
        detailsFields = []
        detailsAttachments = []
        detailsTotp = ""
        detailsExpires = 0
        detailsError = ""
        historyVersions = []
        historyError = ""
        detailsLoading = true
        detailsLoaded = false
        lastError = ""
        api.loadDetails(path, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
    }

    function pickEntry(path) {
        if (editing || creatingEntry) {
            passwords.leaveEditor(() => selectEntry(path))
        } else {
            selectEntry(path)
        }
    }

    function retryDetails() {
        if (selectedPath.length === 0 || detailsLoading) {
            return
        }
        detailsError = ""
        detailsLoading = true
        api.loadDetails(selectedPath, !!detailsEntry.hasTotp, false, detailsEntry.totpPeriod || 30)
    }

    function setDetails(path, fields, attachments, totp, validUntil) {
        if (path !== selectedPath) {
            return
        }
        detailsFields = fields
        detailsAttachments = attachments || []
        detailsError = ""
        detailsLoaded = true
        detailsLoading = false
        detailsTotp = totp || ""
        detailsExpires = validUntil || 0
        if (messageText.length === 0 || !messageError) {
            lastError = ""
        }
    }

    function setDetailsError(path, message) {
        if (path !== selectedPath) {
            return
        }
        detailsError = message
        detailsLoaded = false
        detailsLoading = false
    }

    function selectAllVisible() {
        const paths = main.filtered().map(entry => entry.path)
        main.selectedPaths = paths
        if (paths.length > 0 && main.selectedPath === "") {
            selectEntry(paths[0])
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
        main.pickEntry(path)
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
        if (!opened) {
            return
        }
        if (editing || creatingEntry) {
            passwords.leaveEditor(() => startNew(group))
            return
        }
        creatingEntry = true
        editing = false
        pendingEditorPath = ""
        reportEditorState()
        api.editEntry("")
    }

    function startEdit() {
        if (!selectedPath || !opened || editing) {
            return
        }
        if (creatingEntry) {
            passwords.leaveEditor(startEdit)
            return
        }
        editing = true
        pendingEditorPath = selectedPath
        reportEditorState()
        api.editEntry(selectedPath)
    }

    function setEditorValues(path, values, snapshot, protectedList, options) {
        if ((!editing && !creatingEntry) || (path || "") !== (pendingEditorPath || "")) {
            return
        }
        pendingEditorPath = path || ""
        pendingEditorValues = values || ({})
        pendingEditorSnapshot = snapshot || ""
        pendingEditorProtected = protectedList || []
        pendingEditorOptions = options || ({})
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

    function iconOf(entry) {
        return ((_, icons) => icons[entry.site || ""] || entry.icon || "")(iconRevision, siteIcons)
    }

    function setWebsiteIcon(site, icon, quality) {
        let changed = false
        for (const entry of entries) {
            if (entry.site === site || (entry.sites === site && quality > (entry.iconQuality || 0))) {
                entry.site = site
                entry.icon = icon
                entry.iconQuality = quality
                changed = true
            }
        }
        if (changed) {
            siteIcons[site] = icon
            iconRevision++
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

    function openChangePassword() {
        lastError = ""
        changePasswordWrongCurrent = false
        changePasswordOpen = true
        if (!changePasswordDialog) {
            changePasswordDialog = changePasswordComponent.createObject(main.contentItem, { "main": main })
        }
        changePasswordDialog.open()
    }

    function changePasswordFinished() {
        if (!changePasswordDialog || !changePasswordDialog.opened) {
            return
        }
        changePasswordDialog.busy = false
        changePasswordDialog.accept()
    }

    function openRecovery() {
        lastError = ""
        recoverError = ""
        recoverOpen = true
    }

    function submitRecovery() {
        if (recoverDialog.password.length === 0 || !main.api) {
            return
        }
        main.api.recover(recoverDialog.password)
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
        detailsError = ""
        historyError = ""
        duplicateOpen = false
        pendingShowPath = itemById(path).path ? "" : path
        savedPath = path
        main.editorResetRequested()
        reportEditorState()
    }

    function handleScreen(screen, data) {
        if (screen === "wizardField") {
            main.wizardField = data
        } else if (screen === "devices") {
            if (!data.failed) {
                main.setDevices(data)
            }
        } else if (screen === "invite") {
            main.showInvite(data)
        } else if (screen === "listen" && !data.failed) {
            const wasEnabled = main.listen.enabled
            main.listen = data
            main.listenLoaded = true
            main.listenFailed = false
            if (main.addDeviceOpen && main.temporaryListen && wasEnabled && !data.enabled) {
                main.temporaryListen = false
                main.closeAddDevice(true)
                main.showMessage(qsTr("The vault locked, so other devices can no longer connect."), true)
            }
            if (main.addDeviceOpen) {
                main.prepareInvite()
            }
        } else if (screen === "join") {
            main.join = data
        } else if (screen === "joinLink") {
            main.joinLinkAnswered(data)
        } else if (screen === "guest") {
            if (data && data.failed) {
                main.guestAnswered(data.failed)
            } else if (main.addDeviceOpen) {
                const joined = data && data.state === "joined" && (!main.guest || main.guest.state !== "joined")
                main.guest = data
                main.guestAnswered("")
                if (joined) {
                    main.joinedFingerprint = data.fingerprint
                    main.temporaryListen = false
                    main.refreshListen()
                    main.api.loadDevices()
                }
            }
        } else if (screen === "camera") {
            if (data.code !== undefined) {
                main.cameraCodeRead(data.code)
            } else {
                main.camera = Object.assign({}, main.camera, data)
            }
        } else if (screen === "trash") {
            main.trash = data
            main.setScreenLoaded("trash")
        } else if (screen === "health") {
            main.health = data
            main.setScreenLoaded("health")
        } else if (screen === "loading") {
            main.setScreenLoading(data.screen, data.loading)
        } else if (screen === "error") {
            main.setScreenError(data.screen, data.message)
        } else if (screen === "history") {
            if (!data || data.path !== main.selectedPath) {
                return
            }
            if (data.error) {
                main.historyVersions = []
                main.historyError = data.error
            } else {
                main.historyError = ""
                main.historyVersions = data
                main.historyReloaded()
            }
        } else if (screen === "historyVersion") {
            if (data && data.path === main.selectedPath) {
                main.updateHistoryVersion(data.version, data.error ? { "loadError": data.error } : { "fields": data.fields, "loaded": true })
            }
        } else if (screen === "detailsError") {
            if (data) {
                main.setDetailsError(data.path || "", data.error || "")
            }
        } else if (screen === "editorConflict") {
            if (data.editor === "main" && editing && pendingEditorPath === data.path) {
                pendingEditorReload = true
                api.editEntry(data.path)
            }
        } else if (screen === "editorError") {
            if (data && ((creatingEntry && (data.path || "") === "") || pendingEditorPath === (data.path || ""))) {
                editing = false
                creatingEntry = false
                main.editorResetRequested()
                reportEditorState()
            }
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
        return entries.filter(entry => Groups.within(entry.group, name)).length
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
        const chips = grouped.chips
        const names = grouped.groups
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

    function selectionMoves(group) {
        const paths = selectedPaths.length > 0 ? selectedPaths : (selectedPath ? [selectedPath] : [])
        const moves = []
        const previous = []
        for (const path of paths) {
            const entry = itemById(path)
            moves.push({ "id": path, "group": group ? group : null })
            previous.push({ "id": path, "group": entry.group ? entry.group : null })
        }
        return { "moves": JSON.stringify(moves), "previous": JSON.stringify(previous), "count": paths.length }
    }

    function moveSelectedTo(group) {
        const selection = selectionMoves(group)
        if (selection.count === 0) {
            return
        }
        api.moveEntries(selection.moves, selection.previous, group || "")
        selectedPaths = []
    }

    function moveSelectedToNewGroup(name) {
        const selection = selectionMoves(name)
        if (selection.count === 0) {
            api.createGroup(name)
            return
        }
        api.createGroupAndMove(name, selection.moves, selection.previous)
        selectedPaths = []
    }

    function createGroupFromMenu(moveSelection) {
        groupDialogMove = moveSelection === true
        groupDialogTitle = qsTr("New group")
        groupDialogEdit = false
        groupDialogName = ""
        groupDialogTarget = ""
        groupDialogError = ""
        groupDialogOpen = true
    }
    property string groupDialogTitle: "New group"
    property bool groupDialogEdit: false
    property bool groupDialogMove: false
    property bool groupDialogOpen: false
    property string groupDialogName: ""
    property string groupDialogTarget: ""
    property string groupDialogError: ""
    property string pendingGroupSelect: ""
    onGroupDialogNameChanged: if (groupDialogError.length > 0) { groupDialogError = "" }

    function renameGroupFromMenu(name) {
        groupDialogTitle = qsTr("Rename group")
        groupDialogEdit = true
        groupDialogName = name
        groupDialogTarget = name
        groupDialogError = ""
        groupDialogOpen = true
    }

    function submitGroupDialog() {
        const name = groupDialogName.trim()
        if (!name) {
            groupDialogError = qsTr("Enter a name for the group.")
            return false
        }
        if (name.indexOf("/") >= 0) {
            groupDialogError = qsTr("Choose a group name without /")
            return false
        }
        if (Array.from(name).length > 64) {
            groupDialogError = qsTr("Group names are limited to 64 characters")
            return false
        }
        const existing = groupList().find(group => group.toLowerCase() === name.toLowerCase())
        if (groupDialogEdit) {
            if (name === groupDialogTarget) {
                groupDialogOpen = false
                return true
            }
            if (existing && existing !== groupDialogTarget) {
                groupDialogError = qsTr("This group already exists")
                return false
            }
            if (currentGroup === groupDialogTarget) {
                pendingGroupSelect = name
            }
            api.renameGroup(groupDialogTarget, name)
        } else {
            if (existing) {
                groupDialogError = qsTr("This group already exists")
                return false
            }
            if (groupDialogMove) {
                moveSelectedToNewGroup(name)
            } else {
                pendingGroupSelect = name
                api.createGroup(name)
            }
        }
        groupDialogOpen = false
        return true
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
        importExportPage.view.setRowDetails(details)
    }

    function setPasswordChecked(ok, message) {
        importExportPage.view.setPasswordChecked(ok, message)
    }

    function chooseEntriesFor(name) {
        chooseGroup = name
        const ticked = {}
        for (const entry of entries) {
            if (Groups.within(entry.group, name)) {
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
            const member = Groups.within(entry.group, chooseGroup)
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
        return Groups.within(entry.group, chooseGroup)
    }

    function saveChoose() {
        const moves = []
        const previous = []
        for (const entry of entries) {
            const was = member(entry)
            const ticked = !!chooseTicked[entry.path]
            if (ticked !== was) {
                moves.push({ "id": entry.path, "group": ticked ? chooseGroup : null })
                previous.push({ "id": entry.path, "group": entry.group ? entry.group : null })
            }
        }
        if (moves.length > 0) {
            api.moveEntries(JSON.stringify(moves), JSON.stringify(previous), "")
        }
        chooseEntriesOpen = false
    }

    function refreshListen() {
        listenFailed = false
        listenLoaded = false
        lastError = ""
        api.loadListen()
    }

    function waitingText(names) {
        return names && names.length > 0
            ? qsTr("Update these devices to change this hidden space: %1.").arg(names.join(", ")) + " " + qsTr("If one is no longer in use, open Tessera with the master password and remove it in Devices.")
            : qsTr("Update your other devices to change this hidden space.")
    }

    signal cardPageRequested(int index)

    function refreshDevices() {
        devicesFailed = false
        devicesLoaded = false
        lastError = ""
        api.loadDevices()
    }

    function handleScreenFailed(screen) {
        if (screen === "devices") {
            devicesLoaded = true
            devicesFailed = true
        } else if (screen === "listen") {
            listenLoaded = false
            listenFailed = true
        }
    }

    function refreshDevicesIfJoining() {
        if (invite !== null) {
            api.watchDevices()
        }
    }

    function setDevices(list) {
        devices = list || []
        if (devicesFailed) {
            lastError = ""
        }
        devicesLoaded = true
        devicesFailed = false
        if (invite !== null && guest === null) {
            const known = baselineDevices.map(device => device.fingerprint)
            const joined = devices.find(device => !device.this && known.indexOf(device.fingerprint) < 0)
            if (joined) {
                joinedFingerprint = joined.fingerprint
                joiningResult = qsTr("%1 was added").arg(joined.name)
                invite = null
                pollTimer.stop()
                if (temporaryListen) {
                    temporaryListen = false
                    api.setListen(true, false)
                }
            }
        }
    }

    function keyboardUsed(used) { ThemeJs.state().keyboard = used }
    function userActivity() { if (api && api.touch) api.touch() }
    property bool temporaryListen: false
    property bool networkTold: false
    readonly property bool tellingNetwork: !networkTold && listen.permission === "asks" && !listen.enabled && !listen.managed && listenLoaded
    function networkUnderstood() {
        networkTold = true
        prepareInvite()
    }
    function openBrowsers() {
        selectSection("settings")
        settingsPage.browsersOpen = true
    }

    function openAddDevice() {
        temporaryListen = false
        networkTold = false
        baselineDevices = devices.slice()
        invite = null
        joiningResult = ""
        guest = null
        addDeviceOpen = true
        refreshListen()
        api.lookForCamera()
    }
    function prepareInvite() {
        if (listen.enabled) {
            if (invite === null && guest === null && joiningResult.length === 0) {
                api.addDevice("")
            }
        } else if (!listen.managed && !temporaryListen && !tellingNetwork) {
            temporaryListen = true
            api.setListen(true, true)
        }
    }
    property bool addDeviceOpen: false
    readonly property bool screenErrorInline: (section === "devices" && devicesFailed) || (listenFailed && (section === "settings" || addDeviceOpen))

    function showInvite(data) {
        if (!addDeviceOpen || data.failed) {
            if (data.failed) {
                lastError = data.failed
                listenFailed = true
            }
            return
        }
        inviteNow = main.status.now ? Number(main.status.now) : Date.now()
        inviteShownAt = Date.now()
        countdownNow = Date.now()
        invite = data
        pollTimer.restart()
        countdownTimer.restart()
    }

    function closeAddDevice(quiet) {
        if (guest !== null) {
            dropGuest()
            temporaryListen = false
        }
        addDeviceOpen = false
        invite = null
        joiningResult = ""
        pollTimer.stop()
        countdownTimer.stop()
        if (temporaryListen) {
            temporaryListen = false
            if (!quiet) api.setListen(false, true)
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
        removeDeviceName = device.name
        removeDeviceOpen = true
    }

    function restoreTrash(path) {
        api.restoreEntries(JSON.stringify([path]))
    }

    function timeAgo(millis, now) {
        const at = now !== undefined && now !== null ? Number(now) : main.now
        return Groups.ago(Math.max(0, Math.floor((at - millis) / 1000)))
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

    function currentLanguageName() {
        const code = settings.language || "system"
        for (let index = 1; index < languages.length; ++index) {
            if (languages[index][0] === code) {
                return languages[index][1]
            }
        }
        const system = Qt.locale().name
        for (let index = 1; index < languages.length; ++index) {
            if (system === languages[index][0] || system.split("_")[0] === languages[index][0]) {
                return languages[index][1]
            }
        }
        return languages[1][1]
    }

    function openHistory() {
        historyVersions = []
        historyError = ""
        detailsTab = "history"
        api.loadHistory(selectedPath)
    }

    function versionKey(version) {
        return Versions.key(version)
    }

    function loadHistoryVersion(version) {
        if (selectedPath.length === 0) {
            return
        }
        updateHistoryVersion(version, { "loadError": "" })
        api.loadHistoryVersion(selectedPath, JSON.stringify(version))
    }

    function updateHistoryVersion(version, change) {
        if (!historyVersions || historyVersions.path !== selectedPath) {
            return
        }
        const key = versionKey(version)
        const versions = historyVersions.versions.map(shown => versionKey(shown.version) === key ? Object.assign({}, shown, change) : shown)
        historyVersions = Object.assign({}, historyVersions, { "versions": versions })
    }

    function restoreVersion(version, message) {
        api.revertVersion(selectedPath, JSON.stringify(version), message || "")
        detailsTab = "details"
    }

    function setProfileBusy(busy) {
        wizardBusy = busy
        if (busy) {
            wizardError = ""
        }
    }
    property string wizardError: ""
    property string wizardField: ""
    onWizardErrorChanged: wizardField = ""



    function copyPairingLink(link, expires) {
        const until = Math.min(expires, Date.now() + 300000)
        const time = new Date(until).toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
        api.copyLink(link, qsTr("Link copied. Use it before %1, then it is cleared from the clipboard.").arg(time), until / 1000)
    }

    function copy(text, label) {
        api.copyValue(text, label || qsTr("Copied"), Date.now() / 1000 + 15, true)
        showMessage(label || qsTr("Copied"), false)
    }

    function recordShortcutKey(event) {
        const mods = event.modifiers
        const modifier = Shown.recorded((mods & Qt.MetaModifier) !== 0, (mods & Qt.ControlModifier) !== 0, (mods & Qt.AltModifier) !== 0, (mods & Qt.ShiftModifier) !== 0)
        const key = event.key
        if (key === Qt.Key_Control || key === Qt.Key_Shift || key === Qt.Key_Alt || key === Qt.Key_Meta || key === Qt.Key_Super_L || key === Qt.Key_Super_R) {
            return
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

    Timer { id: messageTimer; objectName: "messageTimer"; interval: 6000; onTriggered: main.messageText = "" }
    Timer { id: pollTimer; interval: 2000; repeat: true; onTriggered: main.refreshDevicesIfJoining() }
    Timer { id: countdownTimer; interval: 1000; repeat: true; running: main.invite !== null; onTriggered: main.countdownNow = Date.now() }
    onCountdownSecondsChanged: if (addDeviceOpen && invite !== null && countdownSeconds <= 30 && guest === null) prepareNextInvite()
    function prepareNextInvite() {
        invite = null
        prepareInvite()
    }
    readonly property bool opened: status.known === true && status.vault === true && status.unlocked === true
    onOpenedChanged: if (opened) firewallTimer.restart()
    Timer { id: firewallTimer; interval: 12000; onTriggered: if (main.opened) main.api.loadListen() }
    Timer {
        id: statusTimer
        interval: main.visible ? 5000 : 30000
        repeat: true
        running: true
        onTriggered: {
            main.api.requestStatus()
            if (main.opened && main.listen.firewall) {
                main.api.loadListen()
            }
        }
    }

    signal focusSearchRequested()
    signal editorResetRequested()
    signal editorValuesRequested()
    signal editorTotpRequested()
    property string pendingEditorPath: ""
    property var pendingEditorValues: ({})
    property string pendingEditorSnapshot: ""
    property var pendingEditorProtected: []
    property var pendingEditorOptions: ({})
    property int searchRevision: 0
    property string pendingEditorTotp: ""
    property bool pendingEditorTotpReplace: false
    property string pendingEditorTotpOld: ""
    property string pendingEditorTotpNew: ""
    property string pendingEditorTotpSite: ""
    readonly property bool shortcutsEnabled: visible && !recordingShortcut
    readonly property bool vaultShortcutsEnabled: shortcutsEnabled && opened
    readonly property var shortcuts: ({
        "search": searchShortcut.nativeText,
        "new": newShortcut.nativeText,
        "edit": editShortcut.nativeText,
        "sync": syncShortcut.nativeText,
        "lock": lockShortcut.nativeText,
        "sections": [sectionShortcut1, sectionShortcut2, sectionShortcut3, sectionShortcut4, sectionShortcut5, sectionShortcut6, sectionShortcut7].map(shortcut => shortcut.nativeText)
    })

    Shortcut { id: searchShortcut; sequence: "Ctrl+F"; enabled: main.vaultShortcutsEnabled; onActivated: { main.section = "passwords"; main.focusSearchRequested() } }
    Shortcut { id: newShortcut; sequence: "Ctrl+N"; enabled: main.vaultShortcutsEnabled; onActivated: main.startNew("") }
    Shortcut { id: editShortcut; sequence: "Ctrl+E"; enabled: main.vaultShortcutsEnabled; onActivated: main.startEdit() }
    Shortcut { sequence: "Delete"; enabled: main.vaultShortcutsEnabled && main.section === "passwords" && !main.editing && !main.creatingEntry; onActivated: main.deleteSelected() }
    Shortcut { sequence: "Ctrl+,"; enabled: main.vaultShortcutsEnabled; onActivated: main.selectSection("settings") }
    Shortcut { id: syncShortcut; sequence: "F5"; enabled: main.vaultShortcutsEnabled; onActivated: main.api.syncNow() }
    Shortcut { id: lockShortcut; sequence: "Ctrl+L"; enabled: main.vaultShortcutsEnabled; onActivated: main.api.lock() }
    Shortcut { sequence: "Ctrl+W"; enabled: main.shortcutsEnabled; onActivated: main.close() }
    Shortcut { id: sectionShortcut1; sequence: "Ctrl+1"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 0; onActivated: main.selectSection(main.sectionNames[0][0]) }
    Shortcut { id: sectionShortcut2; sequence: "Ctrl+2"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 1; onActivated: main.selectSection(main.sectionNames[1][0]) }
    Shortcut { id: sectionShortcut3; sequence: "Ctrl+3"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 2; onActivated: main.selectSection(main.sectionNames[2][0]) }
    Shortcut { id: sectionShortcut4; sequence: "Ctrl+4"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 3; onActivated: main.selectSection(main.sectionNames[3][0]) }
    Shortcut { id: sectionShortcut5; sequence: "Ctrl+5"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 4; onActivated: main.selectSection(main.sectionNames[4][0]) }
    Shortcut { id: sectionShortcut6; sequence: "Ctrl+6"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 5; onActivated: main.selectSection(main.sectionNames[5][0]) }
    Shortcut { id: sectionShortcut7; sequence: "Ctrl+7"; enabled: main.vaultShortcutsEnabled && main.sectionNames.length > 6; onActivated: main.selectSection(main.sectionNames[6][0]) }
    Shortcut { sequence: "Escape"; enabled: main.visible && main.recordingShortcut; onActivated: main.recordingShortcut = false }

    property Item focusLeft: null

    Item {
        id: focusHome
        objectName: "focusHome"
        Accessible.role: Accessible.Pane
        Accessible.name: main.title
        Keys.onTabPressed: main.focusFromHome(true, Qt.TabFocusReason)
        Keys.onBacktabPressed: main.focusFromHome(false, Qt.BacktabFocusReason)
        Keys.onEscapePressed: main.stepBack()
        Keys.onPressed: event => passwords.typeToSearch(event)
    }

    function holdKeyboard() {
        if (opened && (activeFocusItem === null || activeFocusItem === contentItem || !activeFocusItem.visible)) {
            focusHome.forceActiveFocus()
        }
    }

    function stepBack() {
        if (section === "importExport") {
            importExportPage.view.back()
        } else if (toolSections.indexOf(section) >= 0) {
            backToSettings()
        } else if (section === "settings") {
            settingsPage.stepBack()
        }
    }

    function focusFromHome(forward, reason) {
        const next = (focusLeft || focusHome).nextItemInFocusChain(forward)
        focusLeft = null
        if (next) {
            next.forceActiveFocus(reason)
        }
    }

    Rectangle {
        anchors.fill: parent
        color: theme.window
        z: -1
    }

    RowLayout {
        id: windowContent
        objectName: "windowContent"
        anchors.fill: parent
        spacing: 0

        Sidebar {
            id: sidebar
            objectName: "sidebar"
            main: main
            visible: main.status.known && !!main.status.vault && main.status.unlocked === true && !(main.section === "importExport" && importExportPage.view.onboarding)
            Layout.preferredWidth: shownWidth
            Layout.minimumWidth: shownWidth
            Layout.maximumWidth: shownWidth
            Layout.fillHeight: true
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: main.form === "list" ? theme.pageMargin : 0
                spacing: theme.spaceL

                WelcomePage {
                    id: welcome
                    main: main
                    visible: main.status.known && !main.status.vault
                    objectName: "welcome"
                    onStepChanged: {
                        setupStepTimer.restart()
                        Qt.callLater(main.fit)
                    }
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                }

                EmptyState {
                    objectName: "serviceDown"
                    visible: main.status.unreachable === true
                    iconName: "alert"
                    iconColor: theme.warning
                    title: qsTr("Tessera cannot open your vault yet")
                    text: main.status.vaultTrouble || qsTr("Its background service is not running. Tessera goes on by itself as soon as it runs. If this stays, restart the computer.")
                    actionText: qsTr("Try again")
                    actionObjectName: "serviceDownRetry"
                    onActionTriggered: main.api.requestStatus()
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                }

                UnlockPage {
                    id: unlock
                    main: main
                    visible: main.status.known && main.status.vault && !main.status.unlocked
                    objectName: "mainUnlock"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                }

                Item {
                    visible: main.status.known && main.status.vault && main.status.unlocked
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    PasswordsPage {
                        id: passwords
                        main: main
                        anchors.fill: parent
                        visible: main.section === "passwords"
                        objectName: "passwordsView"
                    }

                    DevicesPage {
                        main: main
                        anchors.fill: parent
                        visible: main.section === "devices"
                        objectName: "devicesView"
                    }

                    HealthPage {
                        main: main
                        anchors.fill: parent
                        visible: main.section === "health"
                        objectName: "healthView"
                    }

                    JournalPage {
                        id: journalPage
                        main: main
                        anchors.fill: parent
                        visible: main.section === "activity"
                    }

                    ImportExportPage {
                        id: importExportPage
                        main: main
                        anchors.fill: parent
                        visible: main.section === "importExport"
                    }

                    TrashPage {
                        main: main
                        anchors.fill: parent
                        visible: main.section === "trash"
                        objectName: "trashView"
                    }

                    SettingsPage {
                        id: settingsPage
                        main: main
                        anchors.fill: parent
                        visible: main.section === "settings"
                        objectName: "settingsView"
                    }
                }
            }

            ColumnLayout {
                objectName: "messageBanners"
                visible: !main.locked
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 2 * theme.spaceXxl
                width: Math.min(parent.width - 2 * theme.spaceXxl, theme.pageWidth)
                spacing: theme.spaceS
                z: 1

                Banner {
                    id: messageBar
                    Layout.fillWidth: true
                    text: main.messageText
                    error: main.messageError
                    textObjectName: "messageText"
                    actionText: main.undoMessage.length > 0 && main.undoMessage === main.messageText ? qsTr("Undo") : ""
                    actionObjectName: "undoButton"
                    onActionTriggered: {
                        main.taskPending = main.taskUndo
                        main.api.undo()
                    }
                    onCloseRequested: main.messageText = ""
                    onHoveredChanged: {
                        if (hovered) {
                            messageTimer.stop()
                        } else if (main.messageText.length > 0) {
                            messageTimer.restart()
                        }
                    }
                }

                Banner {
                    Layout.fillWidth: true
                    text: main.opened && main.listen.firewall && main.section === "passwords" ? qsTr("Your other devices cannot reach this computer yet.") : ""
                    textObjectName: "firewallBanner"
                    actionText: qsTr("What to do")
                    actionObjectName: "firewallBannerAction"
                    onActionTriggered: main.selectSection("devices")
                    onCloseRequested: main.api.firewallSeen()
                }
                Banner {
                    Layout.fillWidth: true
                    text: main.status.known && main.status.vault && main.status.unlocked && !main.changePasswordOpen && !main.screenErrorInline ? main.lastError : ""
                    error: true
                    textObjectName: "errorText"
                    onCloseRequested: main.lastError = ""
                }
            }
        }
    }

    function generatorLength(style, wanted) {
        const info = generatorLengths[style]
        return !info ? 0 : wanted >= info.from && wanted <= info.to ? wanted : info.initial
    }

    function generatorLengthOptions() {
        const info = generatorLengths[settings.generatorStyle]
        if (!info) {
            return []
        }
        const every = Array.from({ length: info.to - info.from + 1 }, (_, index) => info.from + index)
        if (every.length <= 9) {
            return every
        }
        const kept = [12, 16, 20, 24, 32, info.initial, generatorLength(settings.generatorStyle, settings.generatorLength)]
        return every.filter(value => kept.indexOf(value) >= 0)
    }

    property bool generating: false
    function requestPassword() {
        generating = true
        api.generatePassword(settings.generatorStyle, generatorLength(settings.generatorStyle, settings.generatorLength))
    }
    function takeGenerated(password) {
        if (!generating) {
            return false
        }
        generating = false
        passwords.setPassword(password)
        return true
    }

    function settingsShortcutKeys(event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (recordedShortcut.length > 0) {
                api.setShortcut(recordedShortcut)
            }
            recordingShortcut = false
        } else if (event.key === Qt.Key_Escape) {
            recordingShortcut = false
        } else if ((event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) && (event.modifiers & ~Qt.ShiftModifier) === 0) {
            event.accepted = false
            return
        } else {
            recordShortcutKey(event)
        }
        event.accepted = true
    }

    function waitingLine() {
        const waiting = status.waiting || []
        if (waiting.length === 0) {
            return ""
        }
        return waiting.length === 1 ? qsTr("%1 has not heard of this computer yet, it will sync by itself soon").arg(waiting[0]) : qsTr("Some devices have not heard of this computer yet, they will sync by themselves soon")
    }

    function offlineLine() {
        const offline = status.offline || []
        if (offline.length === 0 || !status.lastSync) {
            return ""
        }
        const ago = Groups.ago(Math.max(0, Math.floor((main.now - status.lastSync) / 1000)))
        return offline.length === 1 ? qsTr("%1 is offline · synced %2").arg(offline[0]).arg(ago) : qsTr("Some devices are offline · synced %1").arg(ago)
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
        if (waitingLine().length > 0) {
            return waitingLine()
        }
        if (offlineLine().length > 0) {
            return offlineLine()
        }
        if (status.newerFormat === true) {
            return qsTr("Synced · Update ›")
        }
        if (status.devices <= 1) {
            return ""
        }
        if (status.lastSync) {
            return qsTr("Synced · %1").arg(Groups.ago(Math.max(0, Math.floor((main.now - status.lastSync) / 1000))))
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
        if (waitingLine().length > 0) {
            return waitingLine()
        }
        if (offlineLine().length > 0) {
            return offlineLine()
        }
        if (status.lastSync) {
            return qsTr("Last synced %1").arg(Groups.ago(Math.max(0, Math.floor((main.now - status.lastSync) / 1000))))
        }
        return qsTr("Not synced yet")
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

    TotpOfferDialog {
        id: totpOfferDialog
        main: main
    }

    property var changePasswordDialog: null

    Component {
        id: changePasswordComponent
        ChangePasswordDialog {
            id: shownChangePassword
            onClosed: Qt.callLater(() => {
                if (!shownChangePassword.main.changePasswordOpen && shownChangePassword.main.changePasswordDialog === shownChangePassword) {
                    shownChangePassword.main.changePasswordDialog = null
                    shownChangePassword.destroy()
                }
            })
        }
    }

    RecoverDialog {
        id: recoverDialog
        main: main
    }

    NewerFormatDialog {
        main: main
    }

    BrowserPairing {
        objectName: "browserPairing"
        main: main
    }

    DuplicateDialog {
        main: main
    }

    DeleteConfirmDialog {
        main: main
    }

    GroupDeleteDialog {
        id: groupDeleteDialog
        objectName: "groupDeleteDialog"
        onConfirmed: (name, trash, destination) => main.api.deleteGroup(name, main.targetJson(trash, destination))
    }
}
