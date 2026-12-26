import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Templates as Templates
import QtQuick.Window
import "Search.js" as Search
import "Groups.js" as Groups
import "Keys.js" as Shown
import "Versions.js" as Versions

ApplicationWindow {
    id: window
    objectName: "overlayWindow"
    readonly property int windowWidth: 580
    readonly property int panelWidth: unlockVisible ? 440 : windowWidth
    width: windowWidth
    height: fixedHeight
    minimumWidth: windowWidth
    maximumWidth: windowWidth
    visible: false
    title: qsTr("Tessera")
    flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    color: "transparent"
    x: Screen.virtualX + Math.round((screenWidth - windowWidth) / 2)
    y: Screen.virtualY + preferredY
    readonly property int preferredY: Math.round(Math.max(24, screenHeight / 2 - 240))
    readonly property int fixedHeight: Math.max(320, screenHeight - preferredY - 24)
    readonly property real dialogHeight: Math.max(duplicateDialog.visible ? duplicateDialog.implicitHeight : 0, groupDeleteDialog.visible ? groupDeleteDialog.implicitHeight : 0, entryDetails.dialogHeight)
    readonly property real menuHeight: moreMenu.visible ? moreButton.mapToItem(panel, 0, moreButton.height).y + moreMenu.implicitHeight + theme.spaceXxl : 0
    readonly property bool endsWithRows: (view === "list" && !unlockVisible || generatedView.visible && generatedView.keptCount > 0) && !statusPanel.visible && !helpReveal.visible
    readonly property real targetHeight: Math.max(42 + 2 * theme.sheetPaddingV, Math.min(fixedHeight, Math.max(mainColumn.implicitHeight + theme.sheetPaddingV + (endsWithRows ? theme.spaceM : theme.sheetPaddingV), dialogHeight + 2 * theme.spaceXxl, menuHeight)))
    readonly property bool awaitsDetails: view === "details" && entryDetails.loading && !entryDetails.fieldsLoaded
    property real heightBeforeDetails: 0
    readonly property real panelHeight: Math.ceil(targetHeight)
    property real shownHeight: panelHeight
    property var movingReveals: ({})
    property int revealsMoving: 0
    property int revealKeys: 0
    property var setInputRegion: (x, y, width, height) => {}
    readonly property rect dialogArea: Qt.rect(panel.x, panel.y, panel.width, panel.height)
    readonly property real dialogAreaRadius: theme.radiusL

    Behavior on shownHeight {
        enabled: window.visible && !theme.reducedMotion && window.revealsMoving === 0
        NumberAnimation { duration: theme.motionQuick; easing.type: Easing.OutCubic }
    }

    onShownHeightChanged: updateInputRegion()
    onPanelWidthChanged: updateInputRegion()

    function updateInputRegion() {
        if (visible) {
            setInputRegion(Math.round((windowWidth - panelWidth) / 2), 0, panelWidth, Math.ceil(shownHeight))
        }
    }

    function revealKey() {
        return revealKeys++
    }

    function noteMoving(key, moving) {
        if (moving) {
            movingReveals[key] = true
        } else {
            delete movingReveals[key]
        }
        revealsMoving = Object.keys(movingReveals).length
    }

    property string status: ""
    property bool statusError: false
    property int clipboardSeconds: 15
    property bool copyOffer: false
    property bool copySecret: false
    property bool permissionOffer: false
    property bool throttled: false
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property var fileExists: null
    property var nextRequest: null

    function setThrottled(seconds, message) {
        const active = seconds > 0
        const showing = statusError && throttleMessage.length > 0 && status === throttleMessage
        throttled = active
        throttleSeconds = active ? seconds : 0
        throttleMessage = active ? message : ""
        if (showing) {
            status = throttleMessage
            statusError = active
        }
    }
    property bool hiddenSpace: false
    property bool vaultExists: true
    property bool undoAvailable: false
    property bool taskPending: false
    property bool taskUndo: false
    property bool desktopReportsFocus: false
    property bool anotherAppActive: Qt.application.state !== Qt.ApplicationActive
    property bool hadFocus: false
    required property var searchEntries
    required property var typedValue
    required property var typedShown
    required property var cardFace
    property var totpReplacement: (oldValue, newValue, site) => ""
    property var fieldProblem: (name, value) => ""
    property var renderMarkdown: (text, link, code) => ({ "blocks": [], "links": [], "head": "", "plain": text, "tooLarge": false })
    property var wifiNetwork: (title, username) => ""
    property var wifiCode: (network, password) => ""
    property var looksMarkdown: text => false
    property var listEdit: (text, cursor) => ({})
    property var highlightMarkdown: (document, colors) => {}
    property var searchBusy: () => false
    property int searchRevision: 0
    property var allEntries: []
    property var targetContext: ({})
    property var availableGroups: []
    property var groupChoices: []
    property var groupChips: [{ "name": "", "label": qsTr("All") }]
    property string currentGroup: ""
    property var tagChips: []
    property string currentTag: ""
    readonly property string ungrouped: "\u0000general"
    property double noticeUntil: 0
    property string savingGeneratedId: ""
    property bool editFromDetails: false
    property bool detailsAfterReload: false
    property bool discardArmed: false
    property double hiddenAt: 0
    property string openedEntryPath: ""
    property real highlightedBefore: 0
    property string rememberedEntryPath: ""
    property double rememberedEntryTime: 0
    property string usedEntryPath: ""
    property double usedEntryTime: 0
    property string pendingEntryPath: ""
    property string view: "list"
    property bool editorDraftAvailable: false
    property bool savingEntry: false
    property string editorIcon: ""
    property var historyVersions: ({})
    property string historyError: ""
    property bool reloadAfterUnlock: false
    property bool pendingEditorReload: false
    property bool pendingEditorSave: false
    property bool resubmitAfterUnlock: false
    property bool loading: false
    property bool duplicateOpen: false
    property bool trashDraftOpen: false
    property string detailsError: ""
    property string duplicatePath: ""
    property string duplicateMessage: ""
    property bool unlockVisible: false
    property bool showMasterPassword: false
    property bool sshKeys: false
    property var generatorLengths: ({})
    property bool helpVisible: false
    property bool helpPinned: false
    property string pendingTotpImport: ""
    property string pendingImportPath: ""
    property var importSources: []
    property var smsCode: null
    property alias generatorStyle: generatedView.style
    property alias generatorLength: generatedView.length
    readonly property int screenWidth: Screen.width > 0 ? Screen.width : 1280
    readonly property int screenHeight: Screen.height > 0 ? Screen.height : 800
    readonly property int rowHeight: Math.max(48, Math.ceil(titleMetrics.height) + Math.ceil(subtitleMetrics.height) + theme.spaceXxs + 2 * theme.spaceS)
    readonly property int rowPitch: rowHeight + theme.spaceXxs
    readonly property int maxListHeight: rowPitch * Math.max(2, Math.min(7, Math.floor((screenHeight - 258) / rowPitch))) - 2
    property int listRows: 0
    readonly property int listAreaHeight: Math.max(rowPitch * (helpReveal.visible ? 1 : 3) - 2, Math.min(maxListHeight - (helpReveal.visible ? helpReveal.implicitHeight + mainColumn.spacing : 0), listRows * rowPitch - 2))
        - (tagStrip.shown ? rowPitch : 0)
    readonly property color errorColor: theme.danger

    signal valueSelected(string path, string field, string action, int totpPeriod)
    signal copyValueRequested(string value, string message, double validUntil, bool sensitive)
    signal urlOpenRequested(string url)
    signal detailsRequested(string path, bool hasTotp, bool silent, int totpPeriod)
    signal historyRequested(string path)
    signal historyVersionRequested(string path, string version)
    signal versionRestoreRequested(string path, string version, string message)
    signal editRequested(string path)
    signal editorTotpCaptureRequested(string path, string site, string oldTotp)
    signal editorTotpDiscardedRequested(string path)
    signal totpReofferRequested(string uri)
    signal editorStateRequested(bool open, string path)
    signal totpImportRequested(string path, string uri)
    signal entryDeleteRequested(string path)
    signal openInMainRequested(string path)
    signal passkeyExportRequested(string path, string credential, string password, string file)
    signal passkeyNameRequested(string path, string credential, string label)
    signal passkeyRemoveRequested(string path, string credential, string site)
    signal taskMarkRequested(string path, string revision, int line, bool done, string label)
    signal groupCreateRequested(string path)
    signal groupRenameRequested(string oldPath, string newPath)
    signal groupDeleteRequested(string path, string target)
    signal saveEntryRequested(var request)
    signal smsCodeSelected(string code, string action)
    signal generatedRequested()
    signal freshPasswordRequested(string style, int length)
    signal generatedUseRequested(string id, string password, string place, string action)
    signal generatedForgetRequested(string id)
    signal generateRequested(string style, int length)
    signal searchAccepted(string text)
    signal searchEdited(string text)
    signal unlockRequested(string password)
    signal lockRequested()
    signal closeRequested(string reason)
    signal setupRequested()
    signal undoRequested()
    signal copyOfferAccepted()
    signal permissionSettingsRequested()
    signal importPreviewRequested(string path, string password, string keyFile, int request)
    signal importRowRequested(string path, string password, string keyFile, string key)
    signal verifyRequested(string password)
    signal importRequested(string path, string password, string keyFile, string placement, string group, int request)
    signal activityRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)
    signal exportRequested(string password, string path, int request)
    signal fileChooseRequested(string kind, string title, string name, int request)

    function translucent(color, opacity) {
        return Qt.rgba(color.r, color.g, color.b, opacity)
    }

    Connections {
        target: window.activeFocusItem
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            const hidden = window.activeFocusItem
            if (!hidden || hidden.visible) {
                return
            }
            window.focusCurrentField()
            if (window.activeFocusItem === hidden) {
                hidden.focus = false
            }
        }
    }

    function focusCurrentField() {
        if (unlockVisible) {
            masterPassword.forceActiveFocus()
        } else if (view === "list") {
            search.focusInput()
        } else if (view === "generated") {
            generatedView.forceActiveFocus()
        } else if (view === "details") {
            entryDetails.forceActiveFocus()
        } else if (view === "groups") {
            groupManager.forceActiveFocus()
        } else if (view === "importExport") {
            importExportView.forceActiveFocus()
        } else if (view === "activity") {
            activityView.forceActiveFocus()
        } else if (view === "history") {
            historyView.forceActiveFocus()
        }
    }

    function notify(message) {
        status = message
        statusError = false
        noticeUntil = Date.now() + 4000
        noticeTimer.restart()
    }

    function toggleHelp() {
        helpVisible = !helpVisible
        helpPinned = helpVisible
    }

    function hideHelp() {
        ctrlHelpTimer.stop()
        helpVisible = false
        helpPinned = false
    }

    signal activity()
    function userActivity() {
        activity()
    }

    function controlHelp(pressed) {
        if (pressed) {
            ctrlHelpTimer.restart()
        } else {
            ctrlHelpTimer.stop()
            if (!helpPinned) {
                helpVisible = false
            }
        }
    }

    function helpModel(currentView) {
        const common = [
            { "keys": "F1 / ?", "label": qsTr("Hotkeys"), "action": "help" },
            { "keys": "Ctrl+L", "label": qsTr("Lock session"), "action": "lock" }
        ]
        if (currentView === "details") {
            return [
                { "keys": "Ctrl+E", "label": qsTr("Edit"), "action": "edit" },
                { "keys": "Ctrl+Shift+O", "label": qsTr("Open in window"), "action": "open-window" },
                { "keys": "Ctrl+H", "label": qsTr("History"), "action": "history" },
                { "keys": "Ctrl+Enter", "label": qsTr("Open URL"), "action": "open" },
                { "keys": "Enter", "label": entryDetails.entry.kind === "login" ? qsTr("Type password") : qsTr("Copy %1").arg(entryDetails.primaryLabel || qsTr("value")), "action": "details-enter" },
            ].concat(entryDetails.entry.kind === "card" ? [
                { "keys": "← / →", "label": qsTr("Card or details"), "action": "" },
                { "keys": "Ctrl+1…5", "label": qsTr("Type number, expiry, CVV, holder, PIN"), "action": "" },
                { "keys": "Ctrl+Alt+1…5", "label": qsTr("Copy them instead"), "action": "" }
            ] : [
                { "keys": "Ctrl+1", "label": qsTr("Type username"), "action": "username" },
                { "keys": "Ctrl+3", "label": qsTr("Type TOTP"), "action": "totp" }
            ]).concat([
                { "keys": "Ctrl+Alt+C", "label": qsTr("Copy secret"), "action": "copy-details-secret" },
                { "keys": "Ctrl+Alt+T", "label": qsTr("Copy TOTP"), "action": "copy-details-totp" },
                { "keys": "Del, Enter", "label": qsTr("Delete"), "action": "delete-entry" },
                { "keys": "PgUp / PgDn", "label": qsTr("Scroll"), "action": "" },
                { "keys": "Esc / Ctrl+D", "label": qsTr("Back"), "action": "back" }
            ]).concat(common)
        }
        if (currentView === "editor") {
            const login = entryForm.hasPassword
            return [
                { "keys": "Ctrl+Enter", "label": qsTr("Save"), "action": "save" }
            ].concat(login ? [
                { "keys": "Ctrl+G", "label": qsTr("Generate"), "action": "generate" }
            ] : []).concat(entryForm.creating ? [
                { "keys": entryForm.kinds.indexOf("ssh") >= 0 ? "Alt+1…5" : "Alt+1…3, Alt+5", "label": qsTr("Entry type"), "action": "" }
            ] : []).concat([
                { "keys": "Ctrl+W", "label": qsTr("Discard"), "action": "cancel" },
                { "keys": "Esc", "label": qsTr("Keep draft"), "action": "keep-draft" },
                { "keys": "F1", "label": qsTr("Hotkeys"), "action": "help" },
                { "keys": "Ctrl+L", "label": qsTr("Lock session"), "action": "lock" }
            ])
        }
        if (currentView === "groups") {
            return [
                { "keys": "Ctrl+N", "label": qsTr("New group"), "action": "new-group" },
                { "keys": "Enter", "label": qsTr("Rename"), "action": "rename-group" },
                { "keys": "Del", "label": qsTr("Delete"), "action": "delete-group" },
                { "keys": "Esc", "label": qsTr("Back"), "action": "back" }
            ].concat(common)
        }
        if (currentView === "generated") {
            return [
                { "keys": "Enter", "label": qsTr("Type"), "action": "type-generated" },
                { "keys": "Ctrl+Alt+2", "label": qsTr("Copy"), "action": "copy-generated" },
                { "keys": "Ctrl+R", "label": qsTr("Generate"), "action": "regenerate" },
                { "keys": "Ctrl+Alt+G", "label": qsTr("Generator settings"), "action": "generator" },
                { "keys": "Ctrl+S", "label": qsTr("Save as login"), "action": "save-generated" },
                { "keys": "Del", "label": qsTr("Forget"), "action": "forget-generated" },
                { "keys": "Esc", "label": qsTr("Back"), "action": "back" }
            ].concat(common)
        }
        if (currentView === "importExport") {
            return [
                { "keys": "Esc", "label": qsTr("Back"), "action": "back" }
            ].concat(common)
        }
        if (currentView === "activity") {
            return [
                { "keys": "Esc", "label": qsTr("Back"), "action": "back" }
            ].concat(common)
        }
        if (currentView === "unlock") {
            return [
                { "keys": "Enter", "label": qsTr("Unlock"), "action": "unlock" },
                { "keys": "Ctrl+H", "label": qsTr("Show / hide"), "action": "toggle-master" },
                { "keys": "Esc", "label": qsTr("Close"), "action": "close" }
            ].concat(common)
        }
        return [
            { "keys": "Enter, click", "label": qsTr("Open"), "action": "details" },
        ].concat(currentEntry()?.kind === "card" ? [
            { "keys": "Ctrl+1", "label": qsTr("Card number"), "action": "slot-1" },
            { "keys": "Ctrl+2", "label": qsTr("Expiry"), "action": "slot-2" },
            { "keys": "Ctrl+3", "label": qsTr("CVV"), "action": "slot-3" },
            { "keys": "Ctrl+4", "label": qsTr("Card holder"), "action": "slot-4" },
            { "keys": "Ctrl+5", "label": qsTr("PIN"), "action": "slot-5" },
            { "keys": "Ctrl+Alt+1…5", "label": qsTr("Copy"), "action": "" }
        ] : [
            { "keys": "Ctrl+1", "label": qsTr("Username"), "action": "username" },
            { "keys": "Ctrl+2", "label": qsTr("Password"), "action": "password" },
            { "keys": "Ctrl+3", "label": qsTr("TOTP"), "action": "totp" },
            { "keys": "Ctrl+Alt+1…3", "label": qsTr("Copy"), "action": "copy-password" }
        ]).concat([
            { "keys": "Ctrl+0", "label": qsTr("Code"), "action": "sms" },
            { "keys": "Ctrl+Enter", "label": qsTr("Open URL"), "action": "open" },
            { "keys": "Ctrl+N", "label": qsTr("New entry"), "action": "new" },
            { "keys": "Ctrl+E", "label": qsTr("Edit"), "action": "edit-current" },
            { "keys": "Ctrl+D", "label": qsTr("Details"), "action": "details" },
            { "keys": "Tab / Shift+Tab", "label": qsTr("Next group"), "action": "next-group" },
            { "keys": "PgUp / PgDn", "label": qsTr("Page"), "action": "" },
            { "keys": "Ctrl+G", "label": qsTr("Manage groups"), "action": "groups" },
            { "keys": "Ctrl+I", "label": qsTr("Import and export"), "action": "import-export" },
            { "keys": "Ctrl+Shift+A", "label": qsTr("Journal"), "action": "activity" },
            { "keys": "Ctrl+P", "label": qsTr("Generated passwords"), "action": "strong-password" },
            { "keys": "Esc", "label": qsTr("Close"), "action": "close" }
        ]).concat(common)
    }

    function copyValue(value, message, validUntil = 0, sensitive = false) {
        copyValueRequested(value, message, validUntil, sensitive)
    }

    function copyDetailsTotp() {
        entryDetails.copyTotp()
    }

    function helpAction(action) {
        const entry = currentEntry()
        switch (action) {
        case "username": choose("username"); break
        case "password": choose("password"); break
        case "totp": choose("totp"); break
        case "sms": chooseSms("type"); break
        case "copy-username": choose("username", "copy"); break
        case "copy-password": choose("password", "copy"); break
        case "copy-totp": choose("totp", "copy"); break
        case "slot-1": chooseSlot(1); break
        case "slot-2": chooseSlot(2); break
        case "slot-3": chooseSlot(3); break
        case "slot-4": chooseSlot(4); break
        case "slot-5": chooseSlot(5); break
        case "open": openEntryUrl(); break
        case "new": startAdd(); break
        case "details": detailsAction(); break
        case "groups": showGroupManager(); break
        case "import-export": showImportExport(); break
        case "activity": showActivity(); break
        case "strong-password": showGenerated(); break
        case "type-generated": generatedView.use("type"); break
        case "copy-generated": generatedView.use("copy"); break
        case "regenerate": requestFreshPassword(); break
        case "save-generated": generatedView.save(); break
        case "forget-generated": generatedView.deleteCurrent(); break
        case "back": detailsAction(); break
        case "edit": editDetails(); break
        case "history": showHistory(); break
        case "edit-current": startEdit(currentEntry()); break
        case "details-enter": detailsEnter(); break
        case "next-group": cycleGroup(false); break
        case "copy-details-secret": entryDetails.copyPrimary(); break
        case "copy-details-totp": copyDetailsTotp(); break
        case "delete-entry": deleteAction(); break
        case "save": entryForm.submit(); break
        case "generate": entryForm.generate(); break
        case "generator": generatedView.settingsOpen = !generatedView.settingsOpen; break
        case "cancel": requestDiscard(); break
        case "keep-draft": closeEditor(); break
        case "new-group": groupManager.startNew(); break
        case "rename-group": groupManager.renameCurrent(); break
        case "delete-group": groupManager.deleteCurrent(); break
        case "unlock": requestUnlock(); break
        case "toggle-master": showMasterPassword = !showMasterPassword; break
        case "help": toggleHelp(); break
        case "lock": lockRequested(); break
        case "close": closeRequested("the Close action"); break
        }
    }

    function detailsAction() {
        if (view === "details" || view === "groups" || view === "generated" || view === "importExport" || view === "activity") {
            groupManager.cancelEditing()
            clearDetailsSecrets()
            view = "list"
            Qt.callLater(focusCurrentField)
        } else {
            showDetails()
        }
    }

    function beginTotpImport(uri) {
        if (view === "editor") {
            closeEditor()
        }
        clearDetailsSecrets()
        pendingTotpImport = uri
        openOverlay("")
    }

    function acceptSelection() {
        if (pendingTotpImport && view === "list") {
            const entry = currentEntry()
            if (!entry || loading || unlockVisible) {
                return
            }
            const uri = pendingTotpImport
            pendingTotpImport = ""
            totpImportRequested(entry.path, uri)
            return
        }
        if (currentEntry()) {
            showDetails()
        }
    }

    function primaryEnter() {
        if (view === "editor") {
            entryForm.submit()
        } else if (pendingTotpImport) {
            acceptSelection()
        } else {
            openEntryUrl()
        }
    }

    function newAction() {
        if (view === "groups") {
            groupManager.startNew()
        } else {
            startAdd()
        }
    }

    function generateAction() {
        if (view === "editor") {
            entryForm.generate()
        } else {
            showGroupManager()
        }
    }

    function deleteAction() {
        if (view === "generated") {
            generatedView.deleteCurrent()
        } else if (view === "groups") {
            groupManager.deleteCurrent()
        } else if (view === "details") {
            const path = entryDetails.entry.path
            pendingEntryPath = neighbourOf(path)
            search.text = ""
            entryDeleteRequested(path)
        }
    }

    function elsewhere() {
        const found = (_ => ranked(allEntries, search.text, false).length)(searchRevision)
        return found > 0 ? (found === 1 ? qsTr("%1 match in All groups").arg(found) : qsTr("%1 matches in All groups").arg(found)) : qsTr("Nothing in the other groups either")
    }

    function neighbourOf(path) {
        for (let index = 0; index < entries.count; ++index) {
            if (entries.get(index).path === path) {
                const next = index + 1 < entries.count ? index + 1 : index - 1
                return next >= 0 ? entries.get(next).path : ""
            }
        }
        return ""
    }

    function pageSize() {
        return Math.max(1, Math.floor(list.height / rowPitch))
    }

    function moveSelection(offset) {
        if (entries.count > 0) {
            list.currentIndex = Math.max(0, Math.min(entries.count - 1, list.currentIndex + offset))
            list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        }
    }

    readonly property bool controlFocused: activeFocusItem instanceof Templates.AbstractButton || activeFocusItem instanceof TextInput || activeFocusItem instanceof TextEdit

    function detailsEnter() {
        if (entryDetails.entry.kind === "login") {
            choose("password")
        } else {
            entryDetails.copyPrimary()
        }
    }

    function showHistory() {
        if (view !== "details" || entryDetails.loading || !entryDetails.entry.path) {
            return
        }
        hideHelp()
        historyVersions = ({})
        historyError = ""
        historyView.openVersion = ""
        view = "history"
        historyRequested(entryDetails.entry.path)
        Qt.callLater(focusCurrentField)
    }

    function setHistory(data) {
        if (!data || data.path !== entryDetails.entry.path) {
            return
        }
        historyError = data.error || ""
        historyVersions = data.error ? ({}) : data
        if (!data.error) {
            historyView.reloaded()
        }
    }

    function setHistoryVersion(data) {
        if (data && data.path === entryDetails.entry.path) {
            updateHistoryVersion(data.version, data.error ? { "loadError": data.error } : { "fields": data.fields, "loaded": true })
        }
    }

    function updateHistoryVersion(version, change) {
        if (!historyVersions.versions || historyVersions.path !== entryDetails.entry.path) {
            return
        }
        const key = Versions.key(version)
        historyVersions = Object.assign({}, historyVersions, { "versions": historyVersions.versions.map(shown => Versions.key(shown.version) === key ? Object.assign({}, shown, change) : shown) })
    }

    function loadHistoryVersion(version) {
        updateHistoryVersion(version, { "loadError": "" })
        historyVersionRequested(entryDetails.entry.path, JSON.stringify(version))
    }

    function restoreVersion(version, message) {
        taskPending = true
        view = "details"
        versionRestoreRequested(entryDetails.entry.path, JSON.stringify(version), message || "")
    }

    function editDetails() {
        if (view === "details" && !entryDetails.loading) {
            startEdit(entryDetails.entry)
        }
    }

    function openInMain() {
        if (view === "details" && !entryDetails.loading && entryDetails.entry.path) {
            openInMainRequested(entryDetails.entry.path)
        }
    }

    function escapeAction() {
        if (helpVisible) {
            hideHelp()
        } else if (unlockVisible) {
            closeRequested("Escape")
        } else if (view === "editor") {
            entryForm.dismiss()
        } else if (view === "generated" && generatedView.deleteId) {
            generatedView.deleteId = ""
        } else if (view === "groups" && groupManager.busyEditing()) {
            groupManager.cancelEditing()
        } else if (view === "importExport") {
            importExportView.back()
        } else if (view === "activity" && activityView.confirming) {
            activityView.cancelUndo()
        } else if (view === "history") {
            if (!historyView.closeOpenVersion()) {
                view = "details"
                Qt.callLater(focusCurrentField)
            }
        } else if (view === "details" || view === "groups" || view === "generated" || view === "activity") {
            detailsAction()
        } else if (search.text.length > 0) {
            search.text = ""
        } else if (currentTag) {
            selectTag(currentTag)
        } else {
            closeRequested("Escape")
        }
    }

    // The entry highlighted here last, for a minute and in the same window, or else the one typed
    // or copied last, for five minutes, unless another entry fits this window better.
    function recentEntryPath() {
        const now = Date.now()
        if (now - rememberedEntryTime <= 60000) {
            return rememberedEntryPath
        }
        if (now - usedEntryTime > 300000) {
            return ""
        }
        const context = Search.windowContext(targetContext)
        const used = allEntries.find(entry => entry.path === usedEntryPath)
        const usedFits = used !== undefined && Search.contextScore(used, context) > 0
        const otherFits = allEntries.some(entry => Search.contextScore(entry, context) > 0)
        return usedFits || !otherFits ? usedEntryPath : ""
    }

    readonly property var loginSlots: ["username", "password", "totp"]
    readonly property var cardSlots: ["card.number", "card.expiry", "card.cvv", "card.holder", "card.pin"]

    function justChanged() {
        const newest = allEntries.reduce((latest, entry) => !latest || (entry.modified || 0) > (latest.modified || 0) ? entry : latest, null)
        return newest && Date.now() - (newest.modified || 0) < 300000 ? newest : null
    }

    function changedSinceHighlight() {
        const changed = justChanged()
        return changed !== null && changed.modified > highlightedBefore
    }

    function rememberUse(path) {
        usedEntryPath = path
        usedEntryTime = Date.now()
        rememberedEntryTime = 0
    }

    function openOverlay(searchText) {
        if (hiddenAt > 0 && Date.now() - hiddenAt > 60000 && view !== "editor") {
            currentGroup = ""
            currentTag = ""
        }
        highlightedBefore = Math.max(rememberedEntryTime, usedEntryTime)
        pendingEntryPath = changedSinceHighlight() ? "" : recentEntryPath()
        list.currentIndex = -1
        search.text = searchText
        status = pendingTotpImport ? qsTr("QR scanned. Select an entry and press Enter to add or replace its TOTP.") : ""
        statusError = false
        hideHelp()
        if (view !== "editor") {
            view = "list"
        }
        show()
        raise()
        requestActivate()
        reloadModel()
        openedEntryPath = currentEntry() ? currentEntry().path : ""
        Qt.callLater(function() {
            focusCurrentField()
            search.selectAll()
            groupStrip.reveal()
        })
    }

    function setTargetContext(caption, resourceClass, desktopFileName) {
        if (targetContext.caption === caption && targetContext.resourceClass === resourceClass
            && targetContext.desktopFileName === desktopFileName) {
            return
        }
        targetContext = {"caption": caption, "resourceClass": resourceClass, "desktopFileName": desktopFileName}
        rememberedEntryPath = ""
        rememberedEntryTime = 0
    }

    function rebuildGroups(groupPaths) {
        const built = Groups.buildGroups(allEntries, groupPaths, ungrouped)
        availableGroups = built.groups
        if (currentGroup && currentGroup !== ungrouped && availableGroups.indexOf(currentGroup) < 0) {
            currentGroup = ""
        }
        groupChips = built.chips
    }

    function selectGroup(name) {
        if (name !== "" && name !== ungrouped && availableGroups.indexOf(name) < 0) {
            return
        }
        currentGroup = name
        reloadModel()
        search.focusInput()
    }

    function rebuildTags() {
        const counts = {}
        for (const entry of allEntries) {
            for (const tag of entry.tags.split(",")) {
                counts[tag] = (counts[tag] || 0) + 1
            }
        }
        const present = theme.tagOrder.filter(tag => counts[tag])
        if (currentTag && present.indexOf(currentTag) < 0) {
            currentTag = ""
        }
        tagChips = present.map(tag => ({
            "name": tag,
            "label": theme.tagLabel(tag) + "  " + counts[tag],
            "tint": theme.tagTint(tag)
        }))
    }

    function selectTag(name) {
        currentTag = currentTag === name ? "" : name
        reloadModel()
        search.focusInput()
    }

    function cycleGroup(reverse) {
        if (unlockVisible || view !== "list" || availableGroups.length === 0) {
            return
        }
        const groups = groupChips.map(chip => chip.name)
        const current = Math.max(0, groups.indexOf(currentGroup))
        const offset = reverse ? groups.length - 1 : 1
        selectGroup(groups[(current + offset) % groups.length])
    }

    function setEntries(entries, groups) {
        allEntries = entries.map(entry => Object.assign({ "sites": entry.site || "", "iconQuality": 0, "tags": "" }, entry))
        rebuildTags()
        const groupPaths = groups !== undefined ? groups : availableGroups
        rebuildGroups(groupPaths)
        groupChoices = groupPaths
        groupManager.setGroups(groupPaths.map(path => {
            let count = 0
            for (const entry of allEntries) {
                if (Groups.within(entry.group, path)) {
                    count += 1
                }
            }
            return { "path": path, "count": count }
        }))
        unlockVisible = false
        loading = false
        if (Date.now() >= noticeUntil) {
            status = pendingTotpImport ? qsTr("QR scanned. Select an entry and press Enter to add or replace its TOTP.") : ""
            statusError = false
        }
        const untouched = openedEntryPath && currentEntry() && currentEntry().path === openedEntryPath && !search.text
        if (untouched && changedSinceHighlight()) {
            list.currentIndex = -1
        }
        openedEntryPath = ""
        reloadModel()
        validateEditor()
        Qt.callLater(focusCurrentField)
        if (detailsAfterReload) {
            detailsAfterReload = false
            showDetails()
        }
        if (resubmitAfterUnlock && view === "editor") {
            resubmitAfterUnlock = false
            requestEditorReload(true)
        } else if (reloadAfterUnlock && view === "editor") {
            reloadAfterUnlock = false
            requestEditorReload(false)
        }
        if (pendingImportPath) {
            const path = pendingImportPath
            pendingImportPath = ""
            Qt.callLater(function() { openImport(path) })
        }
    }

    function setSmsCodes(codes) {
        smsCode = codes && codes.length > 0 ? codes[0] : null
    }

    function chooseSms(action) {
        if (loading || unlockVisible || (view !== "list" && view !== "details")) {
            return
        }
        if (!smsBanner.fresh) {
            status = qsTr("No code in the last 5 minutes")
            statusError = false
            return
        }
        status = ""
        smsCodeSelected(smsCode.code, action)
    }

    function spacedCode(code) {
        return code.length === 6 ? code.slice(0, 3) + " " + code.slice(3) : code
    }

    function requestEditorReload(save) {
        if (view !== "editor" || entryForm.creating || entryForm.originalPath.length === 0) {
            if (save) {
                Qt.callLater(entryForm.submit)
            }
            return
        }
        pendingEditorReload = true
        pendingEditorSave = save
        editRequested(entryForm.originalPath)
    }

    signal secretsForgotten()
    function forgetDraft() {
        entryForm.reset()
        editorDraftAvailable = false
        pendingEditorReload = false
        pendingEditorSave = false
        reloadAfterUnlock = false
        resubmitAfterUnlock = false
        editFromDetails = false
        savingGeneratedId = ""
        if (view === "editor") {
            view = "list"
        }
        reportEditorState()
    }

    function clearSecrets() {
        smsCode = null
        clearDetailsSecrets()
        entryDetails.entry = ({})
        duplicateMessage = ""
        currentGroup = ""
        currentTag = ""
        openedEntryPath = ""
        pendingEntryPath = ""
        allEntries = []
        search.text = ""
        reloadModel()
        rememberedEntryTime = 0
        usedEntryTime = 0
        secretsForgotten()
        generatedView.fresh = ""
        generatedView.setKept([])
        importExportView.reset()
        activityView.reset()
        savingEntry = false
        resubmitAfterUnlock = false
        pendingTotpImport = ""
        pendingImportPath = ""
        if (view === "editor" && (entryForm.creating || entryForm.originalPath.length > 0)) {
            pendingEditorReload = false
            pendingEditorSave = false
            reloadAfterUnlock = !entryForm.creating
            editorDraftAvailable = true
        } else {
            entryForm.reset()
            editorDraftAvailable = false
            if (view !== "list") {
                view = "list"
            }
        }
        reportEditorState()
    }

    function showUnlock() {
        hideHelp()
        clearDetailsSecrets()
        pendingTotpImport = ""
        resubmitAfterUnlock = savingEntry
        savingEntry = false
        if (view !== "list" && view !== "editor") {
            view = "list"
        }
        unlockVisible = true
        loading = false
        status = ""
        statusError = false
        showMasterPassword = false
        masterPassword.clear()
        Qt.callLater(focusCurrentField)
    }

    onStatusChanged: {
        copyOffer = false
        permissionOffer = false
    }

    function offerCopy(message, offered, secret, permission) {
        showError(message)
        permissionOffer = permission === true
        copyOffer = offered
        copySecret = secret
        if (offered) {
            Qt.callLater(() => copyInsteadButton.forceActiveFocus())
        }
    }

    function acceptCopy() {
        if (!copyOffer) {
            return
        }
        const secret = copySecret
        copyOfferAccepted()
        showStatus(secret ? qsTr("Copied. The clipboard clears in %n seconds.", "", clipboardSeconds) : qsTr("Copied"))
    }

    function showError(message) {
        if (taskPending && view === "details") {
            detailsRequested(entryDetails.entry.path, !!entryDetails.entry.hasTotp, false, entryDetails.totpPeriod)
        }
        taskPending = false
        taskUndo = false
        savingEntry = false
        loading = false
        entryDetails.loading = false
        status = message
        statusError = true
        if (unlockVisible && message.length > 0) {
            unlockShake.start()
        }
        if (!visible) {
            show()
            raise()
            requestActivate()
        }
        Qt.callLater(focusCurrentField)
    }

    function ranked(list, query, byRecent) {
        const context = Search.windowContext(targetContext)
        const changed = byRecent && !query.trim() ? justChanged() : null
        const candidates = list.map(entry => ({
            "path": entry.path || "",
            "title": entry.title || "",
            "username": entry.username || "",
            "urls": (entry.urls || entry.url || "").split("\n").filter(url => url.length > 0),
            "group": entry.group || "",
            "tags": entry.tags || "",
            "touched": byRecent ? Math.round((entry.recent || 0) * 1000) : 0,
            "boost": Math.max(Search.contextScore(entry, context), changed && entry.path === changed.path ? Search.JUST_CHANGED : 0)
        }))
        return searchEntries(candidates, query).map(index => list[index])
    }

    function searchFinished() {
        searchRevision++
        if (search.text.trim().length > 0) {
            reloadModel()
        }
    }

    function reloadModel() {
        const selectedPath = pendingEntryPath || (list.currentIndex >= 0 && list.currentIndex < entries.count
            ? entries.get(list.currentIndex).path : "")
        pendingEntryPath = ""
        const groupEntries = currentGroup === ungrouped
            ? allEntries.filter(entry => !entry.group)
            : currentGroup
            ? allEntries.filter(entry => Groups.within(entry.group, currentGroup)) : allEntries
        const tagged = currentTag ? groupEntries.filter(entry => entry.tags.split(",").indexOf(currentTag) >= 0) : groupEntries
        const filtered = ranked(tagged, search.text, !currentGroup && !currentTag)
        let selectedIndex = 0
        for (let index = 0; index < filtered.length; ++index) {
            const row = Object.assign({ "kind": "login", "icon": "", "site": "", "urls": "", "hasPassword": true, "tags": "", "ending": "" }, filtered[index])
            if (index < entries.count) {
                entries.set(index, row)
            } else {
                entries.append(row)
            }
            if (selectedPath && filtered[index].path === selectedPath) {
                selectedIndex = index
            }
        }
        if (entries.count > filtered.length) {
            entries.remove(filtered.length, entries.count - filtered.length)
        }
        listRows = groupEntries.length
        list.currentIndex = filtered.length > 0 ? selectedIndex : -1
    }

    function currentEntry() {
        return list.currentIndex >= 0 && list.currentIndex < entries.count
            ? entries.get(list.currentIndex) : null
    }

    function chooseSlot(slot, action = "type") {
        const entry = view === "details" ? entryDetails.entry : currentEntry()
        if (view !== "generated" && entry && entry.kind === "card") {
            chooseCardField(cardSlots[slot - 1], action)
        } else if (slot <= loginSlots.length) {
            choose(loginSlots[slot - 1], action)
        }
    }

    function chooseCardField(field, action) {
        const entry = view === "details" ? entryDetails.entry : currentEntry()
        if (!entry || loading || unlockVisible || (view !== "list" && view !== "details")) {
            return
        }
        status = ""
        if (view === "list") {
            searchAccepted(search.text)
        }
        rememberUse(entry.path)
        valueSelected(entry.path, field, action, 30)
    }

    function choose(field, action = "type") {
        if (view === "generated") {
            if (field === "password") {
                generatedView.use(action)
            }
            return
        }
        const entry = view === "details" ? entryDetails.entry : currentEntry()
        if (!entry || loading || unlockVisible || (view !== "list" && view !== "details")) {
            return
        }
        const missing = field === "totp" ? !entry.hasTotp : field === "password" ? !entry.hasPassword : !entry.username
        if (missing) {
            status = field === "totp" ? qsTr("This entry has no TOTP") : qsTr("This entry has no %1").arg(field)
            statusError = false
            return
        }
        status = ""
        if (view === "list") {
            searchAccepted(search.text)
        }
        rememberUse(entry.path)
        valueSelected(entry.path, field, action, entry.totpPeriod || 30)
    }

    function openEntryUrl() {
        if (loading || (view !== "list" && view !== "details")) {
            return
        }
        const url = view === "details" ? entryDetails.entry.url : currentEntry()?.url
        if (!url) {
            status = qsTr("This entry has no URL")
            statusError = false
            return
        }
        urlOpenRequested(url)
    }

    function showGenerated() {
        if (loading || unlockVisible || view !== "list") {
            return
        }
        hideHelp()
        status = ""
        statusError = false
        generatedView.fresh = ""
        generatedView.place = targetContext.caption || ""
        generatedView.placeLabel = placeTitle(generatedView.place)
        generatedView.currentIndex = 0
        generatedView.settingsOpen = false
        view = "generated"
        Qt.callLater(focusCurrentField)
        requestFreshPassword()
        generatedRequested()
    }

    function requestFreshPassword() {
        freshPasswordRequested(generatedView.styleSpec.name, generatedView.styleLength)
    }

    function setFreshPassword(password) {
        generatedView.fresh = password
    }

    function setGeneratedPasswords(items) {
        generatedView.setKept(items.map(item => Object.assign({}, item, { "place": placeTitle(item.place || ""), "username": item.username || "" })))
    }

    function placeTitle(place) {
        const title = place.split(/ [—–-] /)[0].trim()
        return title.length > 0 && title.length <= 64 ? title : ""
    }

    function saveGenerated(id, password, place) {
        if (loading || unlockVisible) {
            return
        }
        savingGeneratedId = id
        hideHelp()
        view = "editor"
        status = ""
        statusError = false
        editorDraftAvailable = true
        entryForm.start({ "group": currentGroup === ungrouped ? "" : currentGroup, "title": placeTitle(place) }, true)
        entryForm.setPassword(password)
        reportEditorState()
    }

    function showGroupManager() {
        if (loading || unlockVisible || view !== "list") {
            return
        }
        hideHelp()
        view = "groups"
        Qt.callLater(focusCurrentField)
    }

    function showImportExport() {
        if (loading || unlockVisible || (view !== "list" && view !== "activity")) {
            return
        }
        hideHelp()
        status = ""
        statusError = false
        importExportView.reset()
        view = "importExport"
        Qt.callLater(focusCurrentField)
    }

    function showImportSources() {
        showImportExport()
        if (view === "importExport") {
            importExportView.chooseSource()
        }
    }

    function openImport(path) {
        if (!path) {
            return
        }
        if (loading || unlockVisible || view !== "list") {
            pendingImportPath = path
            return
        }
        pendingImportPath = ""
        showImportExport()
        if (view === "importExport") {
            importExportView.openFile(path)
            Qt.callLater(focusCurrentField)
        }
    }

    function showActivity() {
        if (loading || unlockVisible || view !== "list") {
            return
        }
        hideHelp()
        status = ""
        statusError = false
        activityView.reset()
        view = "activity"
        Qt.callLater(focusCurrentField)
        activityRequested()
    }

    function setImportPreview(preview, request) {
        importExportView.setPreview(preview, request)
    }

    function setImportRowDetails(details) {
        importExportView.setRowDetails(details)
    }

    function setPasswordChecked(ok, message) {
        importExportView.setPasswordChecked(ok, message)
    }

    function showGroupDelete(name, count) {
        groupDeleteDialog.openFor(name, count, groupChoices.filter(choice => choice !== name))
    }

    function deleteTarget(trash, destination) {
        if (trash) {
            return JSON.stringify({ "kind": "trash" })
        }
        if (destination && destination.length > 0) {
            return JSON.stringify({ "kind": "group", "name": destination })
        }
        return JSON.stringify({ "kind": "group" })
    }

    function importFinished(report, request) {
        importExportView.setReport(report, request)
    }

    function setActivity(items, device) {
        activityView.setItems(items, device)
    }

    function setImportUndone(id) {
        importExportView.setImportUndone(id)
    }

    function activityFailed(id, message) {
        const journal = activityView.setFailed(id, message)
        const result = importExportView.setActivityFailed(id, message)
        return journal || result
    }

    function setFileChosen(request, path, error) {
        importExportView.setFileChosen(request, path, error)
    }

    function setUndoPreview(id, preview) {
        activityView.setUndoPreview(id, preview)
        importExportView.setUndoPreview(id, preview)
    }

    function exportFinished(message, request) {
        importExportView.finishExport(message, request)
    }

    function importFailed(message, kind, request) {
        importExportView.openFailed(message, kind, request)
    }

    function exportFailed(message, kind, request) {
        importExportView.exportFailed(message, kind, request)
    }

    function mutationFinished(message) {
        if (view === "editor" && !savingEntry) {
            return
        }
        hideHelp()
        if (taskPending && view === "details") {
            taskPending = false
            taskUndo = true
            notify(message)
            detailsRequested(entryDetails.entry.path, !!entryDetails.entry.hasTotp, false, entryDetails.totpPeriod)
            return
        }
        taskPending = false
        taskUndo = false
        if (view !== "groups") {
            view = "list"
        }
        notify(message)
        Qt.callLater(focusCurrentField)
    }

    function showDetails() {
        const entry = currentEntry()
        if (!entry || loading || view !== "list") {
            return
        }
        entryDetails.entry = {
            "title": entry.title,
            "kind": entry.kind,
            "username": entry.username,
            "url": entry.url,
            "group": entry.group,
            "path": entry.path,
            "site": entry.site,
            "hasPassword": entry.hasPassword,
            "hasTotp": entry.hasTotp,
            "totpPeriod": entry.totpPeriod,
            "tags": entry.tags
        }
        entryDetails.icon = entry.icon
        entryDetails.fields = []
        entryDetails.attachments = []
        entryDetails.totpCode = ""
        entryDetails.totpPeriod = entry.totpPeriod || 30
        entryDetails.fieldsLoaded = false
        entryDetails.ready = false
        entryDetails.loading = true
        heightBeforeDetails = panelHeight
        detailsError = ""
        entryDetails.loadError = ""
        hideHelp()
        view = "details"
        Qt.callLater(focusCurrentField)
        detailsRequested(entry.path, entry.hasTotp, false, entry.totpPeriod || 30)
    }

    function knownIcon(path) {
        const known = allEntries.find(entry => entry.path === path)
        return known && known.icon ? known.icon : entryDetails.entry.path === path ? entryDetails.icon : ""
    }

    function setWebsiteIcon(site, icon, quality) {
        const better = entry => (entry.site === site && !entry.icon)
            || (("\n" + (entry.sites || entry.site || "") + "\n").includes("\n" + site + "\n") && quality > (entry.iconQuality || 0))
        for (const entry of allEntries) {
            if (better(entry)) {
                entry.site = site
                entry.icon = icon
                entry.iconQuality = quality
            }
        }
        for (let index = 0; index < entries.count; ++index) {
            const shown = entries.get(index)
            if (better(shown)) {
                entries.setProperty(index, "site", site)
                entries.setProperty(index, "icon", icon)
                entries.setProperty(index, "iconQuality", quality)
            }
        }
        if (better(entryDetails.entry)) {
            entryDetails.icon = icon
        }
        if (!entryForm.creating && entryForm.originalPath.length > 0) {
            editorIcon = knownIcon(entryForm.originalPath) || editorIcon
        }
    }

    function setDetails(path, fields, attachments, totpCode, validUntil) {
        if (view !== "details" || entryDetails.entry.path !== path) {
            return
        }
        entryDetails.fields = fields
        entryDetails.attachments = attachments
        entryDetails.fieldsLoaded = true
        detailsError = ""
        entryDetails.loadError = ""
        setDetailsTotp(path, totpCode, validUntil)
    }

    function setDetailsTotp(path, totpCode, validUntil) {
        if (view !== "details" || entryDetails.entry.path !== path) {
            return
        }
        entryDetails.expiresAt = validUntil
        entryDetails.rolloverRequested = false
        entryDetails.totpCode = totpCode
        entryDetails.loading = false
        entryDetails.ready = true
        detailsError = ""
        entryDetails.loadError = ""
        entryDetails.updateRemaining()
    }

    function clearDetailsSecrets() {
        entryDetails.fields = []
        entryDetails.attachments = []
        entryDetails.fieldsLoaded = false
        entryDetails.totpCode = ""
        entryDetails.expiresAt = 0
        entryDetails.rolloverRequested = false
        entryDetails.loading = false
        entryDetails.ready = false
        detailsError = ""
    }

    function setDetailsError(path, message) {
        if (view === "details" && entryDetails.entry.path === path) {
            detailsError = message
            entryDetails.loading = false
            entryDetails.loadError = message
        }
    }

    function validateEditor() {
        if (view !== "editor") {
            entryForm.validationError = ""
            return
        }
        const group = entryForm.normalizedGroup()
        const title = entryForm.title.trim() || entryForm.networkTitle
        let error = ""
        if (!title) {
            error = qsTr("Title is required")
        } else if (group.includes("/")) {
            error = qsTr("Group names cannot contain /")
        } else if (entryForm.totpUri.toLowerCase().startsWith("otpauth:")
            && !entryForm.totpUri.toLowerCase().startsWith("otpauth://totp/")) {
            error = qsTr("Only otpauth://totp URIs are supported")
        }
        entryForm.validationError = error
    }

    function reportEditorState() {
        const open = view === "editor"
        editorStateRequested(open, open ? entryForm.originalPath : "")
    }

    function startAdd() {
        if (loading || unlockVisible || view !== "list") {
            return
        }
        hideHelp()
        view = "editor"
        status = ""
        statusError = false
        const group = currentGroup === ungrouped ? "" : currentGroup
        if (editorDraftAvailable && entryForm.creating) {
            entryForm.offerGroup(group)
            Qt.callLater(entryForm.focusTitle)
            return
        }
        editorDraftAvailable = true
        entryForm.start({ "group": group }, true)
        reportEditorState()
    }

    function startEdit(entry) {
        if (loading || unlockVisible || !entry || (view !== "list" && view !== "details")) {
            return
        }
        hideHelp()
        editFromDetails = view === "details"
        if (editorDraftAvailable && !entryForm.creating && entryForm.originalPath === entry.path) {
            view = "editor"
            Qt.callLater(entryForm.focusTitle)
            return
        }
        view = "editor"
        editorDraftAvailable = true
        status = ""
        statusError = false
        editorIcon = entry.icon || knownIcon(entry.path)
        entryForm.start(entry, false)
        reportEditorState()
        loading = true
        editRequested(entry.path)
    }

    function closeEditor() {
        hideHelp()
        resubmitAfterUnlock = false
        discardArmed = false
        view = "list"
        status = ""
        statusError = false
        if (editFromDetails) {
            editFromDetails = false
            showDetails()
        }
        reportEditorState()
        Qt.callLater(focusCurrentField)
    }

    function requestDiscard() {
        if (entryForm.changed() && !discardArmed) {
            discardArmed = true
            status = Shown.hint(qsTr("Press Ctrl+W again to throw this draft away"))
            statusError = false
            return
        }
        discardEditor()
        notify(qsTr("Draft discarded"))
    }

    function editorLoadFailed(path) {
        if (view === "editor" && entryForm.originalPath === path && !entryForm.creating) {
            entryForm.reset()
            editorDraftAvailable = false
            discardArmed = false
            editFromDetails = false
            savingEntry = false
            resubmitAfterUnlock = false
            loading = false
            view = "list"
            reportEditorState()
            Qt.callLater(focusCurrentField)
        }
    }

    function requestTrashEditor() {
        if (!entryForm.originalPath) {
            return
        }
        if (entryForm.changed()) {
            trashDraftOpen = true
            return
        }
        trashEditorNow()
    }

    function trashEditorNow() {
        const path = entryForm.originalPath
        trashDraftOpen = false
        entryForm.reset()
        discardArmed = false
        editorDraftAvailable = false
        editFromDetails = false
        savingEntry = false
        resubmitAfterUnlock = false
        view = "list"
        status = ""
        statusError = false
        reportEditorState()
        if (path.length > 0) {
            pendingEntryPath = neighbourOf(path)
            search.text = ""
            entryDeleteRequested(path)
        }
        Qt.callLater(focusCurrentField)
    }

    function setEditorValues(path, values, snapshot, protectedList, options) {
        loading = false
        if (view === "editor" && entryForm.originalPath === path) {
            if (pendingEditorReload) {
                pendingEditorReload = false
                entryForm.reloadValues(values, snapshot, protectedList || [], options || ({}))
                if (pendingEditorSave) {
                    pendingEditorSave = false
                    Qt.callLater(entryForm.submit)
                } else {
                    reportEditorState()
                    Qt.callLater(focusCurrentField)
                }
                return
            }
            entryForm.setValues(values, snapshot, protectedList || [], options || ({}))
            reportEditorState()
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
        entryForm.reset()
        editorDraftAvailable = false
        duplicatePath = ""
        view = "list"
        if (search.text.length > 0) {
            search.text = ""
        } else {
            reloadModel()
        }
        let found = -1
        for (let index = 0; index < entries.count; ++index) {
            if (entries.get(index).path === path) {
                found = index
                break
            }
        }
        if (found >= 0) {
            list.currentIndex = found
            showDetails()
        }
    }

    function setEditorTotp(path, uri, replace, oldAccount, newAccount, site) {
        if (arguments.length === 1) {
            uri = path
            path = entryForm.originalPath
            replace = false
        }
        loading = false
        show()
        raise()
        requestActivate()
        if (view === "editor" && entryForm.originalPath === path) {
            entryForm.setTotp(uri, replace, oldAccount, newAccount, site)
        } else {
            totpReofferRequested(uri)
        }
    }

    function generatedPassword(password) {
        if (view === "editor") {
            entryForm.setPassword(password)
        }
    }

    function discardEditor() {
        entryForm.reset()
        discardArmed = false
        editorDraftAvailable = false
        savingGeneratedId = ""
        editFromDetails = false
        savingEntry = false
        resubmitAfterUnlock = false
        view = "list"
        status = ""
        statusError = false
        reportEditorState()
        Qt.callLater(focusCurrentField)
    }

    function entrySaved(path, openDetails = false) {
        savingEntry = false
        entryForm.reset()
        importExportView.reset()
        activityView.reset()
        editorDraftAvailable = false
        if (savingGeneratedId) {
            generatedForgetRequested(savingGeneratedId)
            savingGeneratedId = ""
        }
        detailsAfterReload = editFromDetails || openDetails
        editFromDetails = false
        view = "list"
        search.text = ""
        pendingEntryPath = path
        notify(qsTr("Entry saved"))
        reportEditorState()
        Qt.callLater(focusCurrentField)
    }

    function showStatus(message) {
        loading = false
        status = message
        statusError = false
        show()
        raise()
        requestActivate()
        Qt.callLater(focusCurrentField)
    }

    function requestUnlock() {
        if (loading || masterPassword.text.length === 0 || throttled) {
            return
        }
        const password = masterPassword.text
        masterPassword.clear()
        unlockRequested(password)
    }

    function subtitle(entry) {
        return entry.ending || entry.username || (entry.url.startsWith("androidapp://") ? "" : entry.url) || entry.group || ""
    }

    onActiveChanged: {
        if (active) {
            hadFocus = true
        } else {
            deactivated()
        }
    }

    function deactivated() {
        if (!desktopReportsFocus) {
            focusLost("it is no longer the active window")
        }
    }

    function focusLost(reason) {
        if (!hadFocus || !visible || loading || savingEntry || (view === "details" && entryDetails.passkeyExporting) || (view === "importExport" && importExportView.fileDialogRequest !== 0)) {
            return
        }
        if (unlockVisible) {
            return
        }
        if (helpVisible) {
            Qt.callLater(closeIfAnotherAppIsActive, reason)
            return
        }
        hadFocus = false
        closeRequested(reason)
    }

    function closeIfAnotherAppIsActive(reason) {
        if (visible && anotherAppActive) {
            hadFocus = false
            closeRequested(reason)
        }
    }

    onVisibleChanged: {
        if (visible) {
            hadFocus = false
            updateInputRegion()
            Qt.callLater(focusCurrentField)
        } else {
            hiddenAt = Date.now()
            masterPassword.clear()
            showMasterPassword = false
            pendingTotpImport = ""
            if (view === "details") {
                clearDetailsSecrets()
            }
        }
    }

    FontMetrics { id: titleMetrics; font.pixelSize: theme.fontBody; font.weight: Font.DemiBold }
    FontMetrics { id: subtitleMetrics; font.pixelSize: theme.fontCaption }

    TesseraPalette {
        id: theme
    }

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

    Rectangle {
        id: panel
        objectName: "panel"
        Accessible.role: Accessible.Pane
        Accessible.name: window.title
        Accessible.id: "quickWindow"
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: window.panelWidth
        height: window.shownHeight
        radius: theme.radiusL
        color: theme.window
        border.color: theme.mid
        border.width: 1
        clip: true

        ColumnLayout {
            id: mainColumn
            objectName: "mainColumn"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: theme.spaceXxl
            anchors.rightMargin: theme.spaceXxl
            anchors.topMargin: theme.sheetPaddingV
            spacing: theme.spaceL

            GroupManager {
                id: groupManager
                objectName: "groupManager"
                visible: window.view === "groups" && !window.unlockVisible
                busy: window.loading
                Layout.fillWidth: true
                onCloseRequested: window.view = "list"
                onCreateRequested: function(path) { window.groupCreateRequested(path) }
                onRenameRequested: function(oldPath, newPath) { window.groupRenameRequested(oldPath, newPath) }
                onDeleteRequested: function(path, count) { window.showGroupDelete(path, count) }
            }

            GeneratedPasswords {
                id: generatedView
                objectName: "generatedPasswords"
                lengths: window.generatorLengths
                rowHeight: window.rowHeight
                visible: window.view === "generated" && !window.unlockVisible
                busy: window.loading
                Layout.fillWidth: true
                onCloseRequested: window.detailsAction()
                onRegenerateRequested: window.requestFreshPassword()
                onUseRequested: function(id, password, place, action) { window.generatedUseRequested(id, password, place, action) }
                onSaveRequested: function(id, password, place) { window.saveGenerated(id, password, place) }
                onForgetRequested: function(id) { window.generatedForgetRequested(id) }
            }

            ImportExport {
                id: importExportView
                objectName: "importExport"
                hiddenSpace: window.hiddenSpace
                visible: window.view === "importExport" && !window.unlockVisible
                busy: window.loading
                sources: window.importSources
                maxHeight: window.fixedHeight - 2 * theme.sheetPaddingV
                Layout.fillWidth: true
                throttleSeconds: window.throttleSeconds
                throttleMessage: window.throttleMessage
                fileExists: window.fileExists
                nextRequest: window.nextRequest
                onCloseRequested: window.detailsAction()
                onNotify: message => window.notify(message)
                onPreviewRequested: (path, password, keyFile, request) => window.importPreviewRequested(path, password, keyFile, request)
                onRowPreviewRequested: (path, password, keyFile, key) => window.importRowRequested(path, password, keyFile, key)
                onVerifyRequested: password => window.verifyRequested(password)
                onImportRequested: (path, password, keyFile, placement, group, request) => window.importRequested(path, password, keyFile, placement, group, request)
                onExportRequested: (password, path, request) => window.exportRequested(password, path, request)
                onUndoPreviewRequested: id => window.undoPreviewRequested(id)
                onUndoImportRequested: id => window.undoImportRequested(id)
                onEntryRequested: path => window.openInMainRequested(path)
                onFileChooseRequested: (kind, title, name, request) => window.fileChooseRequested(kind, title, name, request)
            }

            Activity {
                id: activityView
                objectName: "activity"
                visible: window.view === "activity" && !window.unlockVisible
                busy: window.loading
                maxHeight: window.fixedHeight - 2 * theme.sheetPaddingV
                Layout.fillWidth: true
                onCloseRequested: window.detailsAction()
                onImportRequested: window.showImportSources()
                onActivityRequested: window.activityRequested()
                onUndoPreviewRequested: id => window.undoPreviewRequested(id)
                onUndoImportRequested: id => window.undoImportRequested(id)
            }

            EntryDetails {
                id: entryDetails
                objectName: "entryDetails"
                holdsHeight: window.awaitsDetails
                Layout.minimumHeight: holdsHeight ? window.heightBeforeDetails - 2 * theme.sheetPaddingV : 0
                shortcuts: ({ "copy": copyPrimaryShortcut.nativeText, "copyTotp": copyTotpShortcut.nativeText, "back": escapeShortcut.nativeText, "openWindow": openWindowShortcut.nativeText, "edit": editShortcut.nativeText, "history": historyShortcut.nativeText })
                cardFace: window.cardFace
                maxDialogHeight: window.fixedHeight
                wifiNetwork: window.wifiNetwork
                wifiCode: window.wifiCode
                renderMarkdown: window.renderMarkdown
                clipboardSeconds: window.clipboardSeconds
                throttleSeconds: window.throttleSeconds
                throttleMessage: window.throttleMessage
                onPasskeyExportRequested: (path, credential, password, file) => window.passkeyExportRequested(path, credential, password, file)
                onPasskeyNameRequested: (path, credential, label) => window.passkeyNameRequested(path, credential, label)
                onPasskeyRemoveRequested: (path, credential, site) => window.passkeyRemoveRequested(path, credential, site)
                onTaskMarkRequested: (path, revision, line, done, label) => {
                    window.taskPending = true
                    window.taskMarkRequested(path, revision, line, done, label)
                }
                visible: window.view === "details" && !window.unlockVisible
                Layout.fillWidth: true
                maxFieldsHeight: Math.max(160, window.fixedHeight - 246)
                onCloseRequested: {
                    window.clearDetailsSecrets()
                    window.view = "list"
                    Qt.callLater(window.focusCurrentField)
                }
                onOpenRequested: window.urlOpenRequested(entry.url)
                onWebsiteOpenRequested: url => window.urlOpenRequested(url)
                onEditRequested: window.startEdit(entry)
                onOpenInWindowRequested: path => window.openInMainRequested(path)
                onRefreshRequested: window.detailsRequested(entryDetails.entry.path, entryDetails.entry.hasTotp, true, entryDetails.totpPeriod)
                onRetryRequested: window.detailsRequested(entryDetails.entry.path, entryDetails.entry.hasTotp, false, entryDetails.totpPeriod)
                onCopyRequested: function(value, message, validUntil, sensitive) {
                    window.rememberUse(entryDetails.entry.path)
                    window.copyValueRequested(value, message, validUntil, sensitive)
                }
                onHistoryRequested: window.showHistory()
            }

            HistoryView {
                id: historyView
                objectName: "quickHistory"
                visible: window.view === "history" && !window.unlockVisible
                Layout.fillWidth: true
                embedded: false
                maxListHeight: Math.max(160, window.fixedHeight - 200)
                versions: window.historyVersions.path === entryDetails.entry.path ? window.historyVersions.versions : null
                nowChanges: window.historyVersions.path === entryDetails.entry.path ? window.historyVersions.now : null
                markdownNotes: !!entryDetails.formattedNote
                renderMarkdown: window.renderMarkdown
                onLinkOpenRequested: url => window.urlOpenRequested(url)
                error: window.historyError
                entryTitle: entryDetails.entry.title || ""
                shortcuts: ({ "back": escapeShortcut.nativeText })
                onBackRequested: window.view = "details"
                onVersionRequested: version => window.loadHistoryVersion(version)
                onRetryRequested: {
                    window.view = "details"
                    window.showHistory()
                }
                onCopyRequested: (value, message, sensitive) => window.copyValueRequested(value, message, 0, sensitive)
                onRestoreRequested: (version, title, when) => {
                    quickRestore.version = version
                    quickRestore.entryTitle = title
                    quickRestore.when = when
                    quickRestore.open()
                }
            }

            EntryForm {
                id: entryForm
                objectName: "entryForm"
                shortcuts: ({ "save": primaryShortcut.nativeText, "cancel": escapeShortcut.nativeText })
                iconSource: entryForm.creating ? "" : window.editorIcon
                typedValue: window.typedValue
                renderMarkdown: window.renderMarkdown
                looksMarkdown: window.looksMarkdown
                listEdit: window.listEdit
                highlightMarkdown: window.highlightMarkdown
                onLinkOpenRequested: url => window.urlOpenRequested(url)
                onCopyValueRequested: (value, message, sensitive) => window.copyValueRequested(value, message, 0, sensitive)
                typedShown: window.typedShown
                totpReplacement: window.totpReplacement
                fieldProblem: window.fieldProblem
                canTrash: true
                visible: window.view === "editor" && !window.unlockVisible
                busy: window.loading
                sshKeys: window.sshKeys
                groups: window.groupChoices
                Layout.fillWidth: true
                onEdited: window.validateEditor()
                onTrashRequested: window.requestTrashEditor()
                onSaveRequested: function(request) {
                    window.savingEntry = true
                    window.saveEntryRequested(request)
                }
                onGenerateRequested: window.generateRequested(generatedView.styleSpec.name, generatedView.styleLength)
                onTotpCaptureRequested: window.editorTotpCaptureRequested(entryForm.originalPath, entryForm.title.trim(), entryForm.totpUri)
                onTotpWaiting: message => window.notify(message)
                onTotpDiscarded: {
                    window.editorTotpDiscardedRequested(entryForm.originalPath)
                    window.notify(qsTr("The scanned code was not saved."))
                }
                onCancelRequested: window.requestDiscard()
                maxCardsHeight: Math.max(160, window.fixedHeight - 166 - (helpReveal.visible ? helpReveal.implicitHeight + mainColumn.spacing : 0) - (statusPanel.visible ? statusPanel.Layout.preferredHeight + mainColumn.spacing : 0))
                onCloseRequested: window.closeEditor()
            }

            ColumnLayout {
                visible: window.view === "list" && !window.unlockVisible
                Layout.fillWidth: true
                spacing: theme.spaceL

                // Collapsed rather than hidden while empty, so the input keeps the focus typing opens it with.
                Rectangle {
                    id: searchBox
                    objectName: "searchBox"
                    readonly property bool shown: true
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    opacity: 1
                    clip: true
                    color: "transparent"

                    SearchBox {
                        id: search
                        objectName: "overlaySearch"
                        anchors.fill: parent
                        placeholder: qsTr("Search")
                        onEdited: function(text) {
                            list.currentIndex = -1
                            window.reloadModel()
                            window.searchEdited(text)
                        }
                        onNextRequested: if (list.currentIndex < entries.count - 1) { list.currentIndex += 1 }
                        onPreviousRequested: if (list.currentIndex > 0) { list.currentIndex -= 1 }
                        onAccepted: window.acceptSelection()
                        onEscapePressed: window.escapeAction()
                        onQuestionPressed: window.toggleHelp()
                        onControlPressed: ctrlHelpTimer.restart()
                        onControlReleased: function() {
                            ctrlHelpTimer.stop()
                            if (!window.helpPinned) {
                                window.helpVisible = false
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 28
                    spacing: theme.spaceS

                    ChipStrip {
                        id: groupStrip
                        objectName: "groupStrip"
                        prefix: "group"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 28
                        model: window.groupChips
                        current: window.currentGroup
                        background: theme.window
                        onPicked: name => window.selectGroup(name)
                    }

                    OverlayButton {
                        id: addEntryButton
                        objectName: "addEntryButton"
                        variant: "quiet"
                        iconName: "plus"
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.startAdd()
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("New entry")
                        hint: qsTr("New entry")
                        shortcut: newShortcut.nativeText
                    }

                    OverlayButton {
                        id: moreButton
                        objectName: "moreButton"
                        variant: "quiet"
                        iconName: "more"
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: moreMenu.popup(moreButton, moreButton.width - moreMenu.width, moreButton.height)
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("More actions")
                        hint: qsTr("More actions")
                        hintSuppressed: moreMenu.visible
                    }

                    TesseraMenu {
                        id: moreMenu
                        objectName: "quickMoreMenu"
                        onClosed: Qt.callLater(window.focusCurrentField)
                        TesseraMenuItem { objectName: "generatedButton"; text: Shown.hint(qsTr("Generated passwords (Ctrl+P)")); onTriggered: window.showGenerated() }
                        TesseraMenuItem { objectName: "helpButton"; text: qsTr("Shortcuts (F1)"); onTriggered: window.toggleHelp() }
                        TesseraMenuSeparator {}
                        TesseraMenuItem { objectName: "manageGroupsButton"; text: Shown.hint(qsTr("Groups (Ctrl+G)")); onTriggered: window.showGroupManager() }
                        TesseraMenuItem { objectName: "importExportButton"; text: Shown.hint(qsTr("Import and export (Ctrl+I)")); onTriggered: window.showImportExport() }
                        TesseraMenuItem { objectName: "activityButton"; text: Shown.hint(qsTr("Journal (Ctrl+Shift+A)")); onTriggered: window.showActivity() }
                    }

                    OverlayButton {
                        objectName: "lockButton"
                        variant: "quiet"
                        iconName: "lock"
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        onClicked: window.lockRequested()
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Lock")
                        hint: qsTr("Lock now")
                        shortcut: lockShortcut.nativeText
                    }

                }

                ChipStrip {
                    id: tagStrip
                    objectName: "tagStrip"
                    prefix: "tag"
                    label: qsTr("Entry type")
                    readonly property bool shown: window.tagChips.length > 0 && (search.text.length > 0 || window.currentTag !== "")
                    visible: shown
                    Layout.fillWidth: true
                    Layout.preferredHeight: shown ? 28 : 0
                    readonly property int room: shown ? (window.rowPitch - 28 - theme.spaceL) / 2 : 0
                    Layout.topMargin: room
                    Layout.bottomMargin: shown ? window.rowPitch - 28 - theme.spaceL - room : 0
                    model: window.tagChips
                    current: window.currentTag
                    background: theme.window
                    onPicked: name => window.selectTag(name)
                }
            }

            Rectangle {
                objectName: "noVaultPanel"
                visible: window.unlockVisible && !window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? Math.max(42, noVaultText.implicitHeight + 2 * theme.spaceM) : 0
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid
                Label {
                    id: noVaultText
                    anchors.left: parent.left
                    anchors.leftMargin: theme.spaceXl
                    anchors.right: setupButton.left
                    anchors.rightMargin: theme.spaceM
                    anchors.verticalCenter: parent.verticalCenter
                    text: qsTr("This computer has no vault yet")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                    wrapMode: Text.WordWrap
                }
                OverlayButton {
                    id: setupButton
                    objectName: "setupTesseraButton"
                    anchors.right: parent.right
                    anchors.rightMargin: theme.spaceS
                    anchors.verticalCenter: parent.verticalCenter
                    height: 30
                    variant: "primary"
                    compact: true
                    text: qsTr("Set up Tessera")
                    onClicked: window.setupRequested()
                }
            }

            Rectangle {
                id: unlockPanel
                objectName: "unlockPanel"
                transform: Shake { id: unlockShake }
                visible: window.unlockVisible && window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: 42
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: masterPassword.activeFocus ? theme.highlight : theme.mid

                Mark {
                    anchors.left: parent.left
                    anchors.leftMargin: theme.spaceXl
                    anchors.verticalCenter: parent.verticalCenter
                    size: 14
                }

                Label {
                    anchors.left: parent.left
                    anchors.right: revealPassword.left
                    anchors.leftMargin: 36
                    anchors.rightMargin: theme.spaceM
                    anchors.verticalCenter: parent.verticalCenter
                    visible: masterPassword.text.length === 0
                    text: qsTr("Master password")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                    elide: Text.ElideRight
                }

                TextInput {
                    id: masterPassword
                    objectName: "masterPasswordField"
                    anchors.left: parent.left
                    anchors.right: revealPassword.left
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 36
                    anchors.rightMargin: theme.spaceM
                    activeFocusOnTab: true
                    enabled: !window.loading
                    echoMode: window.showMasterPassword ? TextInput.Normal : TextInput.Password
                    color: theme.windowText
                    selectionColor: theme.highlight
                    selectedTextColor: theme.highlightedText
                    selectByMouse: true
                    font.pixelSize: theme.fontBody
                    clip: true
                    onAccepted: window.requestUnlock()
                }

                OverlayButton {
                    id: revealPassword
                    objectName: "revealMasterPasswordButton"
                    anchors.right: parent.right
                    anchors.rightMargin: theme.spaceS
                    anchors.verticalCenter: parent.verticalCenter
                    height: 30
                    compact: true
                    focusPolicy: Qt.NoFocus
                    fontSize: theme.fontTiny
                    text: window.showMasterPassword ? qsTr("Hide") : qsTr("Show")
                    onClicked: window.showMasterPassword = !window.showMasterPassword
                }
            }

            Rectangle {
                id: smsBanner
                objectName: "smsBanner"
                property double now: Date.now()
                readonly property bool fresh: !!window.smsCode && now - window.smsCode.received < 300000
                readonly property int age: window.smsCode ? Math.max(0, Math.floor((now - window.smsCode.received) / 60000)) : 0
                visible: window.view === "list" && !window.unlockVisible && fresh
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 50 : 0
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid

                Timer {
                    interval: 5000
                    repeat: true
                    running: window.visible && !!window.smsCode
                    triggeredOnStart: true
                    onTriggered: smsBanner.now = Date.now()
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: theme.spaceXl
                    anchors.rightMargin: theme.spaceM
                    spacing: theme.spaceL

                    Rectangle {
                        Layout.preferredWidth: smsLabel.implicitWidth + 12
                        Layout.preferredHeight: 20
                        radius: theme.radiusS
                        color: theme.selection

                        Label {
                            id: smsLabel
                            anchors.centerIn: parent
                            text: qsTr("Code")
                            color: theme.highlight
                            font.pixelSize: theme.fontTiny
                            font.weight: Font.DemiBold
                        }
                    }
                    Label {
                        objectName: "smsCodeText"
                        text: window.smsCode ? window.spacedCode(window.smsCode.code) : ""
                        color: theme.windowText
                        font.family: "monospace"
                        font.pixelSize: theme.fontTitle
                        font.weight: Font.DemiBold
                    }
                    Label {
                        objectName: "smsCodeSource"
                        Layout.fillWidth: true
                        text: window.smsCode ? qsTr("%1  ·  %2").arg(window.smsCode.sender).arg(smsBanner.age < 1 ? qsTr("just now") : qsTr("%1 min ago").arg(smsBanner.age).replace(/ /g, "\u00a0")) : ""
                        elide: Text.ElideRight
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                    }
                    OverlayButton {
                        objectName: "smsTypeButton"
                        text: qsTr("Type")
                        Layout.preferredHeight: 32
                        enabled: !window.loading
                        onClicked: window.chooseSms("type")
                        hint: qsTr("Type the code")
                        shortcut: smsTypeShortcut.nativeText
                    }
                    OverlayButton {
                        objectName: "smsCopyButton"
                        text: qsTr("Copy")
                        Layout.preferredHeight: 32
                        enabled: !window.loading
                        onClicked: window.chooseSms("copy")
                        hint: qsTr("Copy the code")
                        shortcut: smsCopyShortcut.nativeText
                    }
                }
            }

            ListView {
                id: list
                objectName: "entryList"
                visible: window.view === "list" && !window.unlockVisible && entries.count > 0
                Layout.fillWidth: true
                Layout.leftMargin: -theme.spaceM
                Layout.rightMargin: -theme.spaceM
                Layout.preferredHeight: visible ? window.listAreaHeight : 0
                model: ListModel { id: entries }
                clip: true
                spacing: theme.spaceXxs
                currentIndex: -1
                Accessible.role: Accessible.List
                Accessible.name: qsTr("Entries")
                interactive: contentHeight > height
                boundsBehavior: Flickable.StopAtBounds
                highlightMoveDuration: 0
                cacheBuffer: 60

                onCurrentIndexChanged: {
                    if (currentIndex >= 0) {
                        rememberedEntryPath = entries.get(currentIndex).path
                        rememberedEntryTime = Date.now()
                        Qt.callLater(function() { positionViewAtIndex(currentIndex, ListView.Contain) })
                    }
                }

                delegate: Rectangle {
                    id: entryDelegate
                    required property int index
                    required property string title
                    required property string url
                    required property string group
                    required property string username
                    required property string path
                    required property string kind
                    required property string icon
                    required property bool hasTotp
                    required property int totpPeriod
                    required property string tags
                    required property string ending
                    readonly property var shownTags: tags ? tags.split(",").filter(tag => theme.tagOrder.indexOf(tag) >= 0) : []
                    readonly property bool selected: list.currentIndex === index
                    width: list.width
                    height: window.rowHeight
                    radius: theme.radiusM
                    color: selected ? theme.selection
                        : entryMouse.pressed ? theme.mid : entryMouse.containsMouse ? theme.midlight : "transparent"
                    Accessible.role: Accessible.ListItem
                    Accessible.name: entryTitle.text
                    Accessible.description: entrySubtitle.text
                    Accessible.selectable: true
                    Accessible.selected: selected
                    Accessible.onPressAction: {
                        list.currentIndex = index
                        window.acceptSelection()
                    }

                    MouseArea {
                        id: entryMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: {
                            list.currentIndex = index
                            search.focusInput()
                            window.acceptSelection()
                        }
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: theme.spaceM
                        anchors.rightMargin: theme.spaceM
                        spacing: theme.spaceXl

                        EntryIcon {
                            objectName: "entryIcon"
                            title: entryDelegate.title
                            source: entryDelegate.icon
                            size: 30
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs

                            Row {
                                Layout.fillWidth: true
                                spacing: theme.spaceXs

                                Label {
                                    id: entryTitle
                                    width: Math.min(implicitWidth, parent.width - (entryTags.width > 0 ? entryTags.width + parent.spacing : 0))
                                    text: title || qsTr("Untitled")
                                    elide: Text.ElideRight
                                    color: theme.windowText
                                    font.pixelSize: theme.fontBody
                                    font.weight: Font.DemiBold
                                }
                                Row {
                                    id: entryTags
                                    anchors.verticalCenter: entryTitle.verticalCenter
                                    spacing: theme.spaceXs

                                    Repeater {
                                        model: entryDelegate.shownTags

                                        Rectangle {
                                            required property string modelData
                                            readonly property color tint: theme.tagTint(modelData)
                                            objectName: "entryTag:" + modelData
                                            width: tagLabel.implicitWidth + 10
                                            height: 14
                                            radius: theme.radiusXs
                                            color: Qt.rgba(tint.r, tint.g, tint.b, 0.16)

                                            Label {
                                                id: tagLabel
                                                anchors.centerIn: parent
                                                text: theme.tagLabel(parent.modelData)
                                                color: parent.tint
                                                font.pixelSize: theme.fontTiny
                                                font.weight: Font.DemiBold
                                            }
                                        }
                                    }
                                }
                            }
                            Label {
                                id: entrySubtitle
                                objectName: "entrySubtitle"
                                Layout.fillWidth: true
                                visible: text.length > 0
                                text: window.subtitle({ "ending": ending, "username": username, "url": url, "group": group })
                                elide: Text.ElideRight
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                        }
                    }
                }

                ScrollBar.vertical: TesseraScrollBar {
                    id: listScroll
                }
            }

            Item {
                id: emptyState
                objectName: "quickEmptyState"
                visible: window.view === "list" && !window.unlockVisible && !window.loading && entries.count === 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? window.listAreaHeight : 0

                ColumnLayout {
                    objectName: "quickEmptyVerdict"
                    visible: !(_ => search.text.length > 0 && window.searchBusy())(window.searchRevision)
                    anchors.centerIn: parent
                    spacing: theme.spaceXxs

                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: window.allEntries.length === 0 ? qsTr("No entries yet")
                            : search.text.length > 0 ? qsTr("No matching entries")
                            : qsTr("Nothing in this group yet")
                        color: theme.windowText
                        font.pixelSize: theme.fontSmall
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: window.allEntries.length === 0 ? Shown.hint(qsTr("Ctrl+N adds the first one"))
                            : search.text.length > 0 && window.currentGroup ? window.elsewhere()
                            : search.text.length > 0 ? qsTr("Try another search")
                            : Shown.hint(qsTr("Ctrl+N adds one here"))
                        color: theme.placeholderText
                        font.pixelSize: theme.fontTiny
                    }
                }
            }

            Item {
                id: loadingState
                visible: window.view === "list" && !window.unlockVisible && window.loading && entries.count === 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? window.listAreaHeight : 0

                RowLayout {
                    anchors.centerIn: parent
                    spacing: theme.spaceM

                    TesseraBusyIndicator {
                        running: loadingState.visible
                        Layout.preferredWidth: 20
                        Layout.preferredHeight: 20
                    }
                    Label {
                        text: qsTr("Loading…")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                    }
                }
            }

            Rectangle {
                id: statusPanel
                visible: window.status.length > 0 && !loadingState.visible
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? Math.max(statusText.implicitHeight + 2 * theme.spaceM, copyInsteadButton.visible || undoButton.visible ? theme.controlHeightCompact + 2 * theme.spaceXs : 0) : 0
                radius: theme.radiusM
                color: window.statusError ? translucent(window.errorColor, 0.08) : translucent(theme.windowText, 0.035)

                Label {
                    id: statusText
                    anchors.left: parent.left
                    anchors.right: permissionButton.visible ? permissionButton.left : copyInsteadButton.visible ? copyInsteadButton.left : undoButton.left
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: theme.spaceL
                    anchors.rightMargin: theme.spaceM
                    text: window.status
                    color: window.statusError ? window.errorColor : theme.placeholderText
                    font.pixelSize: theme.fontTiny
                    wrapMode: Text.WordWrap
                }
                OverlayButton {
                    id: undoButton
                    objectName: "undoButton"
                    visible: window.undoAvailable
                    anchors.right: parent.right
                    anchors.rightMargin: theme.spaceXs
                    anchors.verticalCenter: parent.verticalCenter
                    variant: "quiet"
                    compact: true
                    fontSize: theme.fontTiny
                    text: qsTr("Undo")
                    onClicked: {
                        window.taskPending = window.taskUndo && window.view === "details"
                        window.undoRequested()
                    }
                }
                OverlayButton {
                    id: permissionButton
                    objectName: "permissionButton"
                    visible: window.permissionOffer
                    anchors.right: copyInsteadButton.left
                    anchors.rightMargin: theme.spaceXs
                    anchors.verticalCenter: parent.verticalCenter
                    variant: "normal"
                    compact: true
                    fontSize: theme.fontTiny
                    text: qsTr("Open settings")
                    onClicked: window.permissionSettingsRequested()
                }
                OverlayButton {
                    id: copyInsteadButton
                    objectName: "copyInsteadButton"
                    visible: window.copyOffer
                    anchors.right: undoButton.visible ? undoButton.left : parent.right
                    anchors.rightMargin: theme.spaceXs
                    anchors.verticalCenter: parent.verticalCenter
                    variant: "primary"
                    compact: true
                    text: qsTr("Copy instead")
                    Keys.onReturnPressed: clicked()
                    Keys.onEnterPressed: clicked()
                    onClicked: window.acceptCopy()
                }
            }

            Reveal {
                id: helpReveal
                objectName: "helpReveal"
                open: window.helpVisible

                GridLayout {
                    id: helpGrid
                    columns: 2
                    columnSpacing: 6
                    rowSpacing: 6

                    Repeater {
                        model: window.helpModel(window.unlockVisible ? "unlock" : window.view)

                        delegate: Rectangle {
                            id: hint
                            required property var modelData
                            objectName: "help:" + modelData.action
                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            radius: theme.radiusM
                            opacity: window.loading ? 0.5 : 1
                            color: hintMouse.pressed ? theme.mid : hintMouse.containsMouse ? theme.midlight : theme.base

                            Label {
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceL
                                anchors.right: keys.left
                                anchors.rightMargin: theme.spaceS
                                anchors.verticalCenter: parent.verticalCenter
                                text: hint.modelData.label
                                elide: Text.ElideRight
                                color: theme.windowText
                                font.pixelSize: theme.fontCaption
                            }
                            Rectangle {
                                id: keys
                                anchors.right: parent.right
                                anchors.rightMargin: theme.spaceS
                                anchors.verticalCenter: parent.verticalCenter
                                width: keyText.implicitWidth + 12
                                height: 22
                                radius: theme.radiusS
                                color: theme.window
                                border.width: 1
                                border.color: theme.mid

                                Label {
                                    id: keyText
                                    anchors.centerIn: parent
                                    text: Groups.shownKeys(hint.modelData.keys)
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontTiny
                                    font.family: "monospace"
                                }
                            }
                            MouseArea {
                                id: hintMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                enabled: !window.loading
                                onClicked: window.helpAction(hint.modelData.action)
                            }
                        }
                    }
                }
            }

            OverlayButton {
                id: unlockButton
                objectName: "unlockButton"
                Accessible.name: window.loading ? qsTr("Unlocking…") : qsTr("Unlock Tessera")
                variant: "primary"
                visible: window.unlockVisible && window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                enabled: masterPassword.text.length > 0 && !window.loading && !window.throttled
                onClicked: window.requestUnlock()

                contentItem: Item {
                    implicitWidth: unlockRow.implicitWidth
                    implicitHeight: unlockRow.implicitHeight

                    Row {
                    id: unlockRow
                    anchors.centerIn: parent
                    spacing: theme.spaceS

                    TesseraBusyIndicator {
                        visible: window.loading
                        running: visible
                        width: 17
                        height: 17
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: window.loading ? qsTr("Unlocking…") : qsTr("Unlock Tessera")
                        color: unlockButton.enabled ? theme.highlightedText : window.loading ? theme.windowText : theme.placeholderText
                        font.pixelSize: theme.fontCaption
                        font.weight: Font.DemiBold
                    }
                    }
                }
            }
        }
    }

    Timer {
        id: noticeTimer
        interval: 4000
        repeat: false
        onTriggered: {
            if (!window.statusError && Date.now() >= window.noticeUntil) {
                window.status = ""
            }
        }
    }

    Timer {
        id: ctrlHelpTimer
        interval: 550
        repeat: false
        onTriggered: window.helpVisible = true
    }

    Shortcut { sequence: "Ctrl+1"; onActivated: window.chooseSlot(1) }
    Shortcut { sequence: "Ctrl+2"; onActivated: window.chooseSlot(2) }
    Shortcut { sequence: "Ctrl+3"; onActivated: window.chooseSlot(3) }
    Shortcut { sequence: "Ctrl+4"; onActivated: window.chooseSlot(4) }
    Shortcut { sequence: "Ctrl+5"; onActivated: window.chooseSlot(5) }
    Shortcut { sequence: "Ctrl+Alt+1"; onActivated: window.chooseSlot(1, "copy") }
    Shortcut { sequence: "Ctrl+Alt+2"; onActivated: window.chooseSlot(2, "copy") }
    Shortcut { sequence: "Ctrl+Alt+3"; onActivated: window.chooseSlot(3, "copy") }
    Shortcut { sequence: "Ctrl+Alt+4"; onActivated: window.chooseSlot(4, "copy") }
    Shortcut { sequence: "Ctrl+Alt+5"; onActivated: window.chooseSlot(5, "copy") }
    Shortcut { id: smsTypeShortcut; sequence: "Ctrl+0"; onActivated: window.chooseSms("type") }
    Shortcut { id: smsCopyShortcut; sequence: "Ctrl+Alt+0"; onActivated: window.chooseSms("copy") }
    Shortcut { id: copyPrimaryShortcut; sequence: "Ctrl+Alt+C"; enabled: window.view === "details"; onActivated: entryDetails.copyPrimary() }
    Shortcut { id: copyTotpShortcut; sequence: "Ctrl+Alt+T"; enabled: window.view === "details"; onActivated: window.copyDetailsTotp() }
    Shortcut { id: primaryShortcut; sequence: "Ctrl+Return"; onActivated: window.primaryEnter() }
    Shortcut { sequence: "Ctrl+Enter"; onActivated: window.primaryEnter() }
    Shortcut { id: newShortcut; sequence: "Ctrl+N"; onActivated: window.newAction() }
    Shortcut { sequence: "Ctrl+D"; onActivated: window.detailsAction() }
    Shortcut { id: editShortcut; sequence: "Ctrl+E"; enabled: window.view === "details" || window.view === "list"; onActivated: window.view === "details" ? window.editDetails() : window.startEdit(window.currentEntry()) }
    Shortcut { id: openWindowShortcut; sequence: "Ctrl+Shift+O"; enabled: window.view === "details"; onActivated: window.openInMain() }
    Shortcut { sequence: "Return"; enabled: window.view === "details" && !window.controlFocused; onActivated: window.detailsEnter() }
    Shortcut { sequence: "Enter"; enabled: window.view === "details" && !window.controlFocused; onActivated: window.detailsEnter() }
    Shortcut { sequence: "Return"; enabled: window.view === "groups" && !window.controlFocused && !groupManager.creatingNew && !groupManager.editingPath; onActivated: groupManager.activate() }
    Shortcut { sequence: "Enter"; enabled: window.view === "groups" && !window.controlFocused && !groupManager.creatingNew && !groupManager.editingPath; onActivated: groupManager.activate() }
    Shortcut { sequence: "PgDown"; enabled: window.view === "details"; onActivated: entryDetails.scrollBy(1) }
    Shortcut { sequence: "PgUp"; enabled: window.view === "details"; onActivated: entryDetails.scrollBy(-1) }
    Shortcut { sequence: "PgDown"; enabled: window.view === "list"; onActivated: window.moveSelection(window.pageSize()) }
    Shortcut { sequence: "PgUp"; enabled: window.view === "list"; onActivated: window.moveSelection(-window.pageSize()) }
    Shortcut { sequence: "Ctrl+Home"; enabled: window.view === "list"; onActivated: window.moveSelection(-entries.count) }
    Shortcut { sequence: "Ctrl+End"; enabled: window.view === "list"; onActivated: window.moveSelection(entries.count) }
    Shortcut { sequence: "Alt+1"; enabled: window.view === "editor"; onActivated: entryForm.chooseKind("login") }
    Shortcut { sequence: "Alt+2"; enabled: window.view === "editor"; onActivated: entryForm.chooseKind("note") }
    Shortcut { sequence: "Alt+3"; enabled: window.view === "editor"; onActivated: entryForm.chooseKind("card") }
    Shortcut { sequence: "Alt+4"; enabled: window.view === "editor"; onActivated: entryForm.chooseKind("ssh") }
    Shortcut { sequence: "Alt+5"; enabled: window.view === "editor"; onActivated: entryForm.chooseKind("wifi") }
    Shortcut { sequence: "Ctrl+G"; onActivated: window.generateAction() }
    Shortcut { sequence: "Ctrl+Alt+G"; enabled: window.view === "generated"; onActivated: generatedView.settingsOpen = !generatedView.settingsOpen }
    Shortcut { sequence: "Ctrl+W"; enabled: window.view === "editor"; onActivated: window.requestDiscard() }
    Shortcut { sequence: "Ctrl+H"; enabled: window.unlockVisible; onActivated: window.showMasterPassword = !window.showMasterPassword }
    Shortcut { id: lockShortcut; sequence: "Ctrl+L"; onActivated: window.lockRequested() }
    Shortcut { sequence: "Ctrl+C"; enabled: copyInsteadButton.visible; onActivated: window.acceptCopy() }
    Shortcut { sequence: "Delete"; onActivated: window.deleteAction() }
    Shortcut { sequence: "Ctrl+P"; enabled: window.view === "list"; onActivated: window.showGenerated() }
    Shortcut { sequence: "Ctrl+I"; enabled: window.view === "list"; onActivated: window.showImportExport() }
    Shortcut { sequence: "Ctrl+Shift+A"; enabled: window.view === "list"; onActivated: window.showActivity() }
    Shortcut { sequence: "Ctrl+R"; enabled: window.view === "generated"; onActivated: window.requestFreshPassword() }
    Shortcut { sequence: "Ctrl+S"; enabled: window.view === "generated"; onActivated: generatedView.save() }
    Shortcut { sequence: "Return"; enabled: window.view === "generated" && !window.controlFocused; onActivated: generatedView.deleteId ? generatedView.deleteCurrent() : generatedView.use("type") }
    Shortcut { sequence: "Enter"; enabled: window.view === "generated" && !window.controlFocused; onActivated: generatedView.deleteId ? generatedView.deleteCurrent() : generatedView.use("type") }
    Shortcut { sequence: "Ctrl+H"; enabled: window.view === "generated"; onActivated: generatedView.revealed = !generatedView.revealed }
    Shortcut { id: historyShortcut; sequence: "Ctrl+H"; enabled: window.view === "details" && !window.unlockVisible; onActivated: window.showHistory() }
    Shortcut { sequence: "Up"; enabled: window.view === "generated"; onActivated: generatedView.moveSelection(-1) }
    Shortcut { sequence: "Down"; enabled: window.view === "generated"; onActivated: generatedView.moveSelection(1) }
    Shortcut { sequence: "Up"; enabled: window.view === "groups" && !groupManager.busyEditing(); onActivated: groupManager.moveSelection(-1) }
    Shortcut { sequence: "Down"; enabled: window.view === "groups" && !groupManager.busyEditing(); onActivated: groupManager.moveSelection(1) }
    Shortcut { sequence: "F1"; onActivated: window.toggleHelp() }
    Shortcut { sequence: "?"; enabled: window.view !== "list"; onActivated: window.toggleHelp() }
    Shortcut {
        sequence: "Tab"
        enabled: (window.view === "list" || window.view === "editor") && !window.unlockVisible
        onActivated: window.view === "editor" ? entryForm.focusNext(false) : window.cycleGroup(false)
    }
    Shortcut {
        sequence: "Shift+Tab"
        enabled: (window.view === "list" || window.view === "editor") && !window.unlockVisible
        onActivated: window.view === "editor" ? entryForm.focusNext(true) : window.cycleGroup(true)
    }
    AppDialog {
        id: duplicateDialog
        objectName: "duplicateDialog"
        visible: window.duplicateOpen
        preferredWidth: Math.min(theme.dialogWidth, panel.width - 2 * theme.spaceXxl)
        title: qsTr("This entry already exists")
        message: window.duplicateMessage.length > 0 ? window.duplicateMessage : qsTr("An entry with these values already exists in the vault.")
        acceptText: qsTr("Open saved")
        rejectText: qsTr("Keep editing")
        acceptObjectName: "duplicateOpenSaved"
        rejectObjectName: "duplicateKeepEditing"
        onAccepted: window.openDuplicateSaved()
        onClosed: window.duplicateOpen = false
    }

    AppDialog {
        id: trashDraftDialog
        objectName: "overlayTrashDraftDialog"
        visible: window.trashDraftOpen
        title: qsTr("Move to trash?")
        message: qsTr("Your edits to this entry have not been saved.")
        acceptText: qsTr("Move to trash")
        acceptVariant: "danger"
        rejectText: qsTr("Keep editing")
        acceptObjectName: "overlayTrashDraftAccept"
        rejectObjectName: "overlayTrashDraftKeepEditing"
        onAccepted: window.trashEditorNow()
        onClosed: window.trashDraftOpen = false
    }

    Shortcut {
        id: escapeShortcut
        sequence: "Escape"
        onActivated: window.escapeAction()
    }

    RestoreVersionDialog {
        id: quickRestore
        objectName: "quickRestoreDialog"
        main: window
    }

    GroupDeleteDialog {
        id: groupDeleteDialog
        objectName: "groupDeleteDialog"
        onConfirmed: (name, trash, destination) => window.groupDeleteRequested(name, window.deleteTarget(trash, destination))
    }
}
