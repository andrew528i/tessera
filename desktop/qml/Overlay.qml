import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import "Search.js" as Search
import "Groups.js" as Groups

ApplicationWindow {
    id: window
    width: 500
    height: fixedHeight
    visible: false
    title: "Tessera"
    flags: Qt.Dialog | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    color: "transparent"
    x: Screen.virtualX + Math.round((Screen.width - width) / 2)
    y: preferredY
    readonly property int preferredY: Screen.virtualY + Math.round(Math.max(24, Screen.height / 2 - 240))
    readonly property int fixedHeight: Math.max(320, screenHeight - (preferredY - Screen.virtualY) - 24)
    readonly property real targetHeight: Math.max(106, Math.min(fixedHeight, mainColumn.implicitHeight + 28))
    property real panelHeight: targetHeight

    property string status: ""
    property bool statusError: false
    property bool vaultExists: true
    property bool undoAvailable: false
    property bool holdFocus: false
    property bool hadFocus: false
    required property var searchEntries
    required property var typedValue
    required property var typedShown
    required property var cardFace
    property var allEntries: []
    property var targetContext: ({})
    property var availableGroups: []
    property var groupChoices: []
    property var groupChips: [{ "name": "", "label": "All" }]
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
    property string rememberedEntryPath: ""
    property double rememberedEntryTime: 0
    property string usedEntryPath: ""
    property double usedEntryTime: 0
    property string pendingEntryPath: ""
    property string view: "list"
    property bool editorDraftAvailable: false
    property bool savingEntry: false
    property bool resubmitAfterUnlock: false
    property bool loading: false
    property bool unlockVisible: false
    property bool showMasterPassword: false
    property bool sshKeys: false
    property var generatorLengths: ({})
    property bool helpVisible: false
    property bool helpPinned: false
    property string pendingTotpImport: ""
    property var smsCode: null
    property alias generatorStyle: generatedView.style
    property alias generatorLength: generatedView.length
    readonly property int screenHeight: Screen.height > 0 ? Screen.height : 800
    readonly property int rowPitch: 50
    readonly property int maxListHeight: rowPitch * Math.max(2, Math.min(7, Math.floor((screenHeight - 258) / rowPitch))) - 2
    readonly property color errorColor: theme.danger

    signal valueSelected(string path, string field, string action, int totpPeriod)
    signal copyValueRequested(string value, string message, double validUntil, bool sensitive)
    signal urlOpenRequested(string url)
    signal detailsRequested(string path, bool hasTotp, bool silent, int totpPeriod)
    signal editRequested(string path)
    signal editorTotpCaptureRequested()
    signal totpImportRequested(string path, string uri)
    signal entryDeleteRequested(string path)
    signal passkeyExportRequested(string path, string password, string file)
    signal groupCreateRequested(string path)
    signal groupRenameRequested(string oldPath, string newPath)
    signal groupDeleteRequested(string path)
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
    signal closeRequested()
    signal setupRequested()
    signal undoRequested()
    signal importPreviewRequested(string path, string password, string keyFile)
    signal importRequested(string path, string password, string keyFile, string placement, string group)
    signal activityRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)
    signal exportPreviewRequested(string format, string password)
    signal exportRequested(string format, string password, string path)

    function translucent(color, opacity) {
        return Qt.rgba(color.r, color.g, color.b, opacity)
    }

    function focusCurrentField() {
        if (unlockVisible) {
            masterPassword.forceActiveFocus()
        } else if (view === "list") {
            search.forceActiveFocus()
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
            { "keys": "F1 / ?", "label": "Hotkeys", "action": "help" },
            { "keys": "Ctrl+L", "label": "Lock session", "action": "lock" }
        ]
        if (currentView === "details") {
            return [
                { "keys": "Ctrl+E", "label": "Edit", "action": "edit" },
                { "keys": "Ctrl+Enter", "label": "Open URL", "action": "open" },
                { "keys": "Enter", "label": entryDetails.entry.kind === "login" ? "Type password" : "Copy " + (entryDetails.primaryLabel || "value"), "action": "details-enter" },
            ].concat(entryDetails.entry.kind === "card" ? [
                { "keys": "Ctrl+1…5", "label": "Type number, expiry, CVV, holder, PIN", "action": "" },
                { "keys": "Ctrl+Alt+1…5", "label": "Copy them instead", "action": "" }
            ] : [
                { "keys": "Ctrl+1", "label": "Type username", "action": "username" },
                { "keys": "Ctrl+3", "label": "Type TOTP", "action": "totp" }
            ]).concat([
                { "keys": "Ctrl+Alt+C", "label": "Copy secret", "action": "copy-details-secret" },
                { "keys": "Ctrl+Alt+T", "label": "Copy TOTP", "action": "copy-details-totp" },
                { "keys": "Del, Enter", "label": "Delete", "action": "delete-entry" },
                { "keys": "PgUp / PgDn", "label": "Scroll", "action": "" },
                { "keys": "Esc / Ctrl+D", "label": "Back", "action": "back" }
            ]).concat(common)
        }
        if (currentView === "editor") {
            const login = entryForm.kind === "login"
            return [
                { "keys": "Ctrl+Enter", "label": "Save", "action": "save" }
            ].concat(login ? [
                { "keys": "Ctrl+G", "label": "Generate", "action": "generate" }
            ] : []).concat(entryForm.creating ? [
                { "keys": "Alt+1…" + entryForm.kinds.length, "label": "Entry type", "action": "" }
            ] : []).concat([
                { "keys": "Ctrl+W", "label": "Discard", "action": "cancel" },
                { "keys": "Esc", "label": "Keep draft", "action": "keep-draft" },
                { "keys": "F1", "label": "Hotkeys", "action": "help" },
                { "keys": "Ctrl+L", "label": "Lock session", "action": "lock" }
            ])
        }
        if (currentView === "groups") {
            return [
                { "keys": "Ctrl+N", "label": "New group", "action": "new-group" },
                { "keys": "Enter", "label": "Rename", "action": "rename-group" },
                { "keys": "Del", "label": "Delete", "action": "delete-group" },
                { "keys": "Esc", "label": "Back", "action": "back" }
            ].concat(common)
        }
        if (currentView === "generated") {
            return [
                { "keys": "Enter", "label": "Type", "action": "type-generated" },
                { "keys": "Ctrl+Alt+2", "label": "Copy", "action": "copy-generated" },
                { "keys": "Ctrl+R", "label": "Generate", "action": "regenerate" },
                { "keys": "Ctrl+Alt+G", "label": "Generator settings", "action": "generator" },
                { "keys": "Ctrl+S", "label": "Save as login", "action": "save-generated" },
                { "keys": "Del", "label": "Forget", "action": "forget-generated" },
                { "keys": "Esc", "label": "Back", "action": "back" }
            ].concat(common)
        }
        if (currentView === "importExport") {
            return [
                { "keys": "Esc", "label": "Back", "action": "back" }
            ].concat(common)
        }
        if (currentView === "activity") {
            return [
                { "keys": "Esc", "label": "Back", "action": "back" }
            ].concat(common)
        }
        if (currentView === "unlock") {
            return [
                { "keys": "Enter", "label": "Unlock", "action": "unlock" },
                { "keys": "Ctrl+H", "label": "Show / hide", "action": "toggle-master" },
                { "keys": "Esc", "label": "Close", "action": "close" }
            ].concat(common)
        }
        return [
            { "keys": "Enter, click", "label": "Open", "action": "details" },
        ].concat(currentEntry()?.kind === "card" ? [
            { "keys": "Ctrl+1", "label": "Card number", "action": "slot-1" },
            { "keys": "Ctrl+2", "label": "Expiry", "action": "slot-2" },
            { "keys": "Ctrl+3", "label": "CVV", "action": "slot-3" },
            { "keys": "Ctrl+4", "label": "Card holder", "action": "slot-4" },
            { "keys": "Ctrl+5", "label": "PIN", "action": "slot-5" },
            { "keys": "Ctrl+Alt+1…5", "label": "Copy instead", "action": "" }
        ] : [
            { "keys": "Ctrl+1", "label": "Username", "action": "username" },
            { "keys": "Ctrl+2", "label": "Password", "action": "password" },
            { "keys": "Ctrl+3", "label": "TOTP", "action": "totp" },
            { "keys": "Ctrl+Alt+1…3", "label": "Copy instead", "action": "copy-password" }
        ]).concat([
            { "keys": "Ctrl+0", "label": "SMS code", "action": "sms" },
            { "keys": "Ctrl+Enter", "label": "Open URL", "action": "open" },
            { "keys": "Ctrl+N", "label": "New entry", "action": "new" },
            { "keys": "Ctrl+E", "label": "Edit", "action": "edit-current" },
            { "keys": "Ctrl+D", "label": "Details", "action": "details" },
            { "keys": "Tab / Shift+Tab", "label": "Next group", "action": "next-group" },
            { "keys": "PgUp / PgDn", "label": "Page", "action": "" },
            { "keys": "Ctrl+G", "label": "Manage groups", "action": "groups" },
            { "keys": "Ctrl+I", "label": "Import and export", "action": "import-export" },
            { "keys": "Ctrl+Shift+A", "label": "Activity", "action": "activity" },
            { "keys": "Ctrl+P", "label": "Generated passwords", "action": "strong-password" },
            { "keys": "Esc", "label": "Close", "action": "close" }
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
        case "close": closeRequested(); break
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
            entryDetails.deleteRequested(entryDetails.entry.path)
        }
    }

    function elsewhere() {
        const found = ranked(allEntries, search.text, false).length
        return found > 0 ? found + (found === 1 ? " match" : " matches") + " in All groups" : "Nothing in the other groups either"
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

    function detailsEnter() {
        if (entryDetails.entry.kind === "login") {
            choose("password")
        } else {
            entryDetails.copyPrimary()
        }
    }

    function editDetails() {
        if (view === "details" && !entryDetails.loading) {
            startEdit(entryDetails.entry)
        }
    }

    function escapeAction() {
        if (helpVisible) {
            hideHelp()
        } else if (unlockVisible) {
            closeRequested()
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
        } else if (view === "details" || view === "groups" || view === "generated" || view === "activity") {
            detailsAction()
        } else if (search.text.length > 0) {
            search.text = ""
        } else if (currentTag) {
            selectTag(currentTag)
        } else {
            closeRequested()
        }
    }

    // The entry highlighted here last, for a minute and in the same window, or else the one typed
    // or copied last, for five minutes, unless another entry fits this window better.
    function recentEntryPath() {
        const now = Date.now()
        if (now - rememberedEntryTime <= 60000 && rememberedEntryTime > usedEntryTime) {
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

    function rememberUse(path) {
        usedEntryPath = path
        usedEntryTime = Date.now()
    }

    function openOverlay(searchText) {
        if (hiddenAt > 0 && Date.now() - hiddenAt > 60000 && view !== "editor") {
            currentGroup = ""
            currentTag = ""
        }
        pendingEntryPath = recentEntryPath()
        list.currentIndex = -1
        search.text = searchText
        status = pendingTotpImport ? "QR scanned. Select an entry and press Enter to add or replace its TOTP." : ""
        statusError = false
        hideHelp()
        if (view !== "editor") {
            view = "list"
        }
        y = preferredY
        show()
        raise()
        requestActivate()
        reloadModel()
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
        search.forceActiveFocus()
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
        tagChips = present.map(tag => ({ "name": tag, "label": theme.tagLabels[tag] + "  " + counts[tag], "tint": theme.tagTints[tag] }))
    }

    function selectTag(name) {
        currentTag = currentTag === name ? "" : name
        reloadModel()
        search.forceActiveFocus()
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
        const groupPaths = groups !== undefined ? groups : availableGroups.map(
            group => group.split(" / ").join("/"))
        rebuildGroups(groupPaths)
        groupChoices = groupPaths.map(path => path.split("/").join(" / "))
        groupManager.setGroups(groupPaths.map(path => {
            let count = 0
            for (const entry of allEntries) {
                const entryGroup = entry.group.split(" / ").join("/")
                if (entryGroup === path || entryGroup.startsWith(path + "/")) {
                    count += 1
                }
            }
            return { "path": path, "count": count }
        }))
        unlockVisible = false
        loading = false
        if (Date.now() >= noticeUntil) {
            status = pendingTotpImport ? "QR scanned. Select an entry and press Enter to add or replace its TOTP." : ""
            statusError = false
        }
        reloadModel()
        validateEditor()
        Qt.callLater(focusCurrentField)
        if (detailsAfterReload) {
            detailsAfterReload = false
            showDetails()
        }
        if (resubmitAfterUnlock && view === "editor") {
            resubmitAfterUnlock = false
            Qt.callLater(entryForm.submit)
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
            status = "No SMS code in the last 5 minutes"
            statusError = false
            return
        }
        status = ""
        smsCodeSelected(smsCode.code, action)
    }

    function spacedCode(code) {
        return code.length === 6 ? code.slice(0, 3) + " " + code.slice(3) : code
    }

    function clearSecrets() {
        smsCode = null
        clearDetailsSecrets()
        generatedView.fresh = ""
        generatedView.setKept([])
        entryForm.reset()
        importExportView.reset()
        activityView.reset()
        editorDraftAvailable = false
        savingEntry = false
        resubmitAfterUnlock = false
        pendingTotpImport = ""
        if (view !== "list") {
            view = "list"
        }
    }

    // An unlock asked for keeps the editor's draft, and the save it interrupted runs again once the
    // vault is open; locking clears the draft before this.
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

    function showError(message) {
        savingEntry = false
        loading = false
        entryDetails.loading = false
        status = message
        statusError = true
        if (!visible) {
            show()
            raise()
            requestActivate()
        }
        Qt.callLater(focusCurrentField)
    }

    function ranked(list, query, byRecent) {
        const context = Search.windowContext(targetContext)
        const candidates = list.map(entry => ({
            "title": entry.title || "",
            "username": entry.username || "",
            "urls": (entry.urls || entry.url || "").split("\n").filter(url => url.length > 0),
            "group": entry.group || "",
            "tags": entry.tags || "",
            "touched": byRecent ? Math.round((entry.recent || 0) * 1000) : 0,
            "boost": Search.contextScore(entry, context)
        }))
        return searchEntries(candidates, query).map(index => list[index])
    }

    function reloadModel() {
        const selectedPath = pendingEntryPath || (list.currentIndex >= 0 && list.currentIndex < entries.count
            ? entries.get(list.currentIndex).path : "")
        pendingEntryPath = ""
        const groupEntries = currentGroup === ungrouped
            ? allEntries.filter(entry => !entry.group)
            : currentGroup
            ? allEntries.filter(entry => entry.group === currentGroup
                || entry.group.startsWith(currentGroup + " / ")) : allEntries
        const tagged = currentTag ? groupEntries.filter(entry => entry.tags.split(",").indexOf(currentTag) >= 0) : groupEntries
        const filtered = ranked(tagged, search.text, !currentGroup && !currentTag)
        let selectedIndex = 0
        entries.clear()
        for (let index = 0; index < filtered.length; ++index) {
            entries.append(Object.assign({ "kind": "login", "icon": "", "site": "", "urls": "", "hasPassword": true, "tags": "", "ending": "" }, filtered[index]))
            if (selectedPath && filtered[index].path === selectedPath) {
                selectedIndex = index
            }
        }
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
            status = field === "totp" ? "This entry has no TOTP" : "This entry has no " + field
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
            status = "This entry has no URL"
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
        if (loading || unlockVisible || view !== "list") {
            return
        }
        hideHelp()
        status = ""
        statusError = false
        importExportView.reset()
        view = "importExport"
        Qt.callLater(focusCurrentField)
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

    function setImportPreview(preview) {
        importExportView.setPreview(preview)
    }

    function importFinished(report) {
        importExportView.setReport(report)
    }

    function setActivity(items) {
        activityView.setItems(items)
    }

    function setUndoPreview(preview) {
        activityView.setUndoPreview(preview)
    }

    function setExportLosses(losses) {
        importExportView.setExportLosses(losses)
    }

    function exportFinished(message) {
        importExportView.finishExport(message)
    }

    function mutationFinished(message) {
        hideHelp()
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
            "totpPeriod": entry.totpPeriod
        }
        entryDetails.icon = entry.icon
        entryDetails.fields = []
        entryDetails.attachments = []
        entryDetails.totpCode = ""
        entryDetails.totpPeriod = entry.totpPeriod || 30
        entryDetails.loading = true
        hideHelp()
        view = "details"
        Qt.callLater(focusCurrentField)
        detailsRequested(entry.path, entry.hasTotp, false, entry.totpPeriod || 30)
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
    }

    function setDetails(path, fields, attachments, totpCode, validUntil) {
        if (view !== "details" || entryDetails.entry.path !== path) {
            return
        }
        entryDetails.fields = fields
        entryDetails.attachments = attachments
        entryDetails.fieldsLoaded = true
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
    }

    function validateEditor() {
        if (view !== "editor") {
            entryForm.validationError = ""
            return
        }
        const group = entryForm.normalizedGroup()
        const title = entryForm.title.trim()
        let error = ""
        if (!title) {
            error = "Title is required"
        } else if (group.includes("/")) {
            error = "Group names cannot contain /"
        } else if (entryForm.totpUri.toLowerCase().startsWith("otpauth:")
            && !entryForm.totpUri.toLowerCase().startsWith("otpauth://totp/")) {
            error = "Only otpauth://totp URIs are supported"
        }
        entryForm.validationError = error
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
        entryForm.start(entry, false)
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
        Qt.callLater(focusCurrentField)
    }

    function requestDiscard() {
        if (entryForm.changed() && !discardArmed) {
            discardArmed = true
            status = "Press Ctrl+W again to throw this draft away"
            statusError = false
            return
        }
        discardEditor()
        notify("Draft discarded")
    }

    function setEditorValues(path, values, snapshot) {
        loading = false
        if (view === "editor" && entryForm.originalPath === path) {
            entryForm.setValues(values, snapshot)
        }
    }

    function setEditorTotp(uri) {
        if (view === "editor") {
            entryForm.setTotp(uri)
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
        Qt.callLater(focusCurrentField)
    }

    function entrySaved(path) {
        savingEntry = false
        entryForm.reset()
        importExportView.reset()
        activityView.reset()
        editorDraftAvailable = false
        if (savingGeneratedId) {
            generatedForgetRequested(savingGeneratedId)
            savingGeneratedId = ""
        }
        detailsAfterReload = editFromDetails
        editFromDetails = false
        view = "list"
        search.text = ""
        pendingEntryPath = path
        notify("Entry saved")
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
        if (loading || masterPassword.text.length === 0) {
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
            focusLost()
        }
    }

    function focusLost() {
        if (hadFocus && visible && !holdFocus && !loading && !savingEntry && !helpVisible && !unlockVisible
            && !(view === "details" && entryDetails.passkeyExporting)) {
            hadFocus = false
            closeRequested()
        }
    }

    onVisibleChanged: {
        if (visible) {
            hadFocus = false
            y = preferredY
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

    onPreferredYChanged: {
        if (visible) {
            y = preferredY
        }
    }

    Behavior on panelHeight {
        NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
    }

    TesseraPalette {
        id: palette
    }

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
        objectName: "panel"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: window.panelHeight
        radius: 12
        color: palette.window
        border.color: palette.mid
        border.width: 1
        clip: true

        ColumnLayout {
            id: mainColumn
            objectName: "mainColumn"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            anchors.topMargin: 14
            spacing: 10

            GroupManager {
                id: groupManager
                objectName: "groupManager"
                visible: window.view === "groups" && !window.unlockVisible
                busy: window.loading
                Layout.fillWidth: true
                onCloseRequested: window.view = "list"
                onCreateRequested: function(path) { window.groupCreateRequested(path) }
                onRenameRequested: function(oldPath, newPath) { window.groupRenameRequested(oldPath, newPath) }
                onDeleteRequested: function(path) { window.groupDeleteRequested(path) }
            }

            GeneratedPasswords {
                id: generatedView
                objectName: "generatedPasswords"
                lengths: window.generatorLengths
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
                visible: window.view === "importExport" && !window.unlockVisible
                busy: window.loading
                Layout.fillWidth: true
                onCloseRequested: window.detailsAction()
                onNotify: message => window.notify(message)
                onPreviewRequested: (path, password, keyFile) => window.importPreviewRequested(path, password, keyFile)
                onImportRequested: (path, password, keyFile, placement, group) => window.importRequested(path, password, keyFile, placement, group)
                onExportPreviewRequested: (format, password) => window.exportPreviewRequested(format, password)
                onExportRequested: (format, password, path) => window.exportRequested(format, password, path)
            }

            Activity {
                id: activityView
                objectName: "activity"
                visible: window.view === "activity" && !window.unlockVisible
                busy: window.loading
                Layout.fillWidth: true
                onCloseRequested: window.detailsAction()
                onUndoPreviewRequested: id => window.undoPreviewRequested(id)
                onUndoImportRequested: id => window.undoImportRequested(id)
            }

            EntryDetails {
                id: entryDetails
                objectName: "entryDetails"
                cardFace: window.cardFace
                onPasskeyExportRequested: (path, password, file) => window.passkeyExportRequested(path, password, file)
                visible: window.view === "details" && !window.unlockVisible
                Layout.fillWidth: true
                maxFieldsHeight: Math.max(160, window.fixedHeight - 230)
                onCloseRequested: {
                    window.clearDetailsSecrets()
                    window.view = "list"
                    Qt.callLater(window.focusCurrentField)
                }
                onOpenRequested: window.urlOpenRequested(entry.url)
                onWebsiteOpenRequested: url => window.urlOpenRequested(url)
                onEditRequested: window.startEdit(entry)
                onDeleteRequested: function(path) {
                    window.pendingEntryPath = window.neighbourOf(path)
                    search.text = ""
                    window.entryDeleteRequested(path)
                }
                onRefreshRequested: window.detailsRequested(entryDetails.entry.path, entryDetails.entry.hasTotp, true, entryDetails.totpPeriod)
                onCopyRequested: function(value, message, validUntil, sensitive) {
                    window.rememberUse(entryDetails.entry.path)
                    window.copyValueRequested(value, message, validUntil, sensitive)
                }
            }

            EntryForm {
                id: entryForm
                objectName: "entryForm"
                typedValue: window.typedValue
                typedShown: window.typedShown
                visible: window.view === "editor" && !window.unlockVisible
                busy: window.loading
                sshKeys: window.sshKeys
                groups: window.groupChoices
                Layout.fillWidth: true
                onEdited: window.validateEditor()
                onSaveRequested: function(request) {
                    window.savingEntry = true
                    window.saveEntryRequested(request)
                }
                onGenerateRequested: window.generateRequested(generatedView.styleSpec.name, generatedView.styleLength)
                onTotpCaptureRequested: window.editorTotpCaptureRequested()
                onCancelRequested: window.requestDiscard()
                maxCardsHeight: Math.max(160, window.fixedHeight - 150 - (window.helpVisible ? helpGrid.implicitHeight + 10 : 0))
                onCloseRequested: window.closeEditor()
            }

            ColumnLayout {
                visible: window.view === "list" && !window.unlockVisible
                Layout.fillWidth: true
                spacing: searchBox.shown ? mainColumn.spacing : 0

                // Collapsed rather than hidden while empty, so the input keeps the focus typing opens it with.
                Rectangle {
                    id: searchBox
                    objectName: "searchBox"
                    readonly property bool shown: search.text.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: shown ? 42 : 0
                    opacity: shown ? 1 : 0
                    clip: true
                    radius: 8
                    color: palette.base
                    border.width: 1
                    border.color: search.activeFocus ? palette.highlight : palette.mid

                    Mark {
                        anchors.left: parent.left
                        anchors.leftMargin: 13
                        anchors.verticalCenter: parent.verticalCenter
                        size: 14
                    }

                    TextInput {
                        id: search
                        objectName: "searchInput"
                        anchors.left: parent.left
                        anchors.right: clearSearch.left
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 36
                        anchors.rightMargin: 8
                        color: palette.windowText
                        selectionColor: palette.highlight
                        selectedTextColor: palette.highlightedText
                        selectByMouse: true
                        font.pixelSize: 13
                        clip: true
                        onTextChanged: {
                            list.currentIndex = -1
                            window.reloadModel()
                            window.searchEdited(text)
                        }
                        Keys.onDownPressed: {
                            if (list.currentIndex < entries.count - 1) {
                                list.currentIndex += 1
                            }
                        }
                        Keys.onUpPressed: {
                            if (list.currentIndex > 0) {
                                list.currentIndex -= 1
                            }
                        }
                        Keys.onReturnPressed: window.acceptSelection()
                        Keys.onEnterPressed: window.acceptSelection()
                        Keys.onEscapePressed: window.escapeAction()
                        Keys.onPressed: event => {
                            if (event.key === Qt.Key_Question) {
                                window.toggleHelp()
                                event.accepted = true
                            } else {
                                if (event.key === Qt.Key_Control) {
                                    ctrlHelpTimer.restart()
                                }
                                event.accepted = false
                            }
                        }
                        Keys.onReleased: event => {
                            if (event.key === Qt.Key_Control) {
                                ctrlHelpTimer.stop()
                                if (!window.helpPinned) {
                                    window.helpVisible = false
                                }
                            }
                            event.accepted = false
                        }
                    }

                    Rectangle {
                        id: clearSearch
                        anchors.right: parent.right
                        anchors.rightMargin: 6
                        anchors.verticalCenter: parent.verticalCenter
                        width: 30
                        height: 30
                        radius: 7
                        visible: search.text.length > 0
                        color: clearMouse.containsMouse ? translucent(palette.windowText, 0.08) : "transparent"

                        Label {
                            anchors.centerIn: parent
                            text: "×"
                            color: palette.placeholderText
                            font.pixelSize: 17
                        }
                        MouseArea {
                            id: clearMouse
                            objectName: "clearSearchButton"
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                search.clear()
                                search.forceActiveFocus()
                            }
                        }
                    }

                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 28
                    spacing: 6

                    ChipStrip {
                        id: groupStrip
                        objectName: "groupStrip"
                        prefix: "group"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 28
                        model: window.groupChips
                        current: window.currentGroup
                        background: palette.window
                        onPicked: name => window.selectGroup(name)
                    }

                    OverlayButton {
                        id: addEntryButton
                        objectName: "addEntryButton"
                        variant: "quiet"
                        text: "+"
                        fontSize: 18
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.startAdd()
                        ToolTip.visible: hovered
                        ToolTip.text: "New entry (Ctrl+N)"
                    }

                    OverlayButton {
                        objectName: "generatedButton"
                        variant: "quiet"
                        text: "•••"
                        fontSize: 13
                        Layout.preferredWidth: 36
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.showGenerated()
                        ToolTip.visible: hovered
                        ToolTip.text: "Generated passwords (Ctrl+P)"
                    }

                    OverlayButton {
                        objectName: "manageGroupsButton"
                        variant: "quiet"
                        text: "☰"
                        fontSize: 14
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.showGroupManager()
                        ToolTip.visible: hovered
                        ToolTip.text: "Groups (Ctrl+G)"
                    }

                    OverlayButton {
                        objectName: "importExportButton"
                        variant: "quiet"
                        text: "⇅"
                        fontSize: 14
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.showImportExport()
                        ToolTip.visible: hovered
                        ToolTip.text: "Import and export (Ctrl+I)"
                    }

                    OverlayButton {
                        objectName: "helpButton"
                        variant: "quiet"
                        text: "?"
                        fontSize: 13
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        onClicked: window.toggleHelp()
                        Accessible.role: Accessible.Button
                        Accessible.name: "Shortcuts"
                        ToolTip.visible: hovered
                        ToolTip.text: "Shortcuts (F1)"
                    }

                    OverlayButton {
                        objectName: "lockButton"
                        variant: "quiet"
                        text: "Lock"
                        fontSize: 11
                        Layout.preferredWidth: 44
                        Layout.preferredHeight: 28
                        onClicked: window.lockRequested()
                        Accessible.role: Accessible.Button
                        Accessible.name: "Lock"
                        ToolTip.visible: hovered
                        ToolTip.text: "Lock now (Ctrl+L)"
                    }

                    OverlayButton {
                        objectName: "activityButton"
                        variant: "quiet"
                        text: "↺"
                        fontSize: 14
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 28
                        enabled: !window.loading
                        onClicked: window.showActivity()
                        ToolTip.visible: hovered
                        ToolTip.text: "Activity (Ctrl+Shift+A)"
                    }
                }

                ChipStrip {
                    id: tagStrip
                    objectName: "tagStrip"
                    prefix: "tag"
                    readonly property bool shown: window.tagChips.length > 0 && (searchBox.shown || window.currentTag !== "")
                    visible: shown
                    Layout.fillWidth: true
                    Layout.preferredHeight: shown ? 28 : 0
                    Layout.topMargin: shown && !searchBox.shown ? mainColumn.spacing : 0
                    model: window.tagChips
                    current: window.currentTag
                    background: palette.window
                    onPicked: name => window.selectTag(name)
                }
            }

            Rectangle {
                objectName: "noVaultPanel"
                visible: window.unlockVisible && !window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 42 : 0
                radius: 8
                color: palette.base
                border.width: 1
                border.color: palette.mid
                Label {
                    anchors.left: parent.left
                    anchors.leftMargin: 12
                    anchors.right: setupButton.left
                    anchors.rightMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    text: "This computer has no vault yet"
                    color: palette.placeholderText
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }
                OverlayButton {
                    id: setupButton
                    objectName: "setupTesseraButton"
                    anchors.right: parent.right
                    anchors.rightMargin: 5
                    anchors.verticalCenter: parent.verticalCenter
                    width: 110
                    height: 30
                    variant: "primary"
                    fontSize: 11
                    text: "Set up Tessera"
                    onClicked: window.setupRequested()
                }
            }

            Rectangle {
                id: unlockPanel
                objectName: "unlockPanel"
                visible: window.unlockVisible && window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: 42
                radius: 8
                color: palette.base
                border.width: 1
                border.color: masterPassword.activeFocus ? palette.highlight : palette.mid

                Mark {
                    anchors.left: parent.left
                    anchors.leftMargin: 13
                    anchors.verticalCenter: parent.verticalCenter
                    size: 14
                }

                Label {
                    anchors.left: parent.left
                    anchors.right: revealPassword.left
                    anchors.leftMargin: 36
                    anchors.rightMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    visible: masterPassword.text.length === 0
                    text: "Master password"
                    color: palette.placeholderText
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }

                TextInput {
                    id: masterPassword
                    objectName: "masterPasswordField"
                    anchors.left: parent.left
                    anchors.right: revealPassword.left
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 36
                    anchors.rightMargin: 8
                    enabled: !window.loading
                    echoMode: window.showMasterPassword ? TextInput.Normal : TextInput.Password
                    color: palette.windowText
                    selectionColor: palette.highlight
                    selectedTextColor: palette.highlightedText
                    selectByMouse: true
                    font.pixelSize: 13
                    clip: true
                    onAccepted: window.requestUnlock()
                }

                OverlayButton {
                    id: revealPassword
                    objectName: "revealMasterPasswordButton"
                    anchors.right: parent.right
                    anchors.rightMargin: 5
                    anchors.verticalCenter: parent.verticalCenter
                    width: 64
                    height: 30
                    fontSize: 10
                    text: window.showMasterPassword ? "Hide" : "Show"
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
                radius: 8
                color: palette.base
                border.width: 1
                border.color: palette.mid

                Timer {
                    interval: 5000
                    repeat: true
                    running: window.visible && !!window.smsCode
                    triggeredOnStart: true
                    onTriggered: smsBanner.now = Date.now()
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 8
                    spacing: 10

                    Rectangle {
                        Layout.preferredWidth: smsLabel.implicitWidth + 12
                        Layout.preferredHeight: 20
                        radius: 5
                        color: theme.selection

                        Label {
                            id: smsLabel
                            anchors.centerIn: parent
                            text: "SMS"
                            color: palette.highlight
                            font.pixelSize: 10
                            font.weight: Font.DemiBold
                        }
                    }
                    Label {
                        objectName: "smsCodeText"
                        text: window.smsCode ? window.spacedCode(window.smsCode.code) : ""
                        color: palette.windowText
                        font.family: "monospace"
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                    }
                    Label {
                        objectName: "smsCodeSource"
                        Layout.fillWidth: true
                        text: window.smsCode ? window.smsCode.sender + "  ·  " + (smsBanner.age < 1 ? "just now" : smsBanner.age + " min ago") : ""
                        elide: Text.ElideRight
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                    OverlayButton {
                        objectName: "smsTypeButton"
                        text: "Type"
                        Layout.preferredHeight: 32
                        enabled: !window.loading
                        onClicked: window.chooseSms("type")
                        ToolTip.visible: hovered
                        ToolTip.text: "Type the code (Ctrl+0)"
                    }
                    OverlayButton {
                        objectName: "smsCopyButton"
                        text: "Copy"
                        Layout.preferredHeight: 32
                        enabled: !window.loading
                        onClicked: window.chooseSms("copy")
                        ToolTip.visible: hovered
                        ToolTip.text: "Copy the code (Ctrl+Alt+0)"
                    }
                }
            }

            ListView {
                id: list
                objectName: "entryList"
                visible: window.view === "list" && !window.unlockVisible && entries.count > 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? Math.min(Math.max(window.rowPitch * 2 - 2, window.maxListHeight - (window.helpVisible ? helpGrid.implicitHeight + 10 : 0)), contentHeight) : 0
                model: ListModel { id: entries }
                clip: true
                spacing: 2
                currentIndex: -1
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
                    readonly property var shownTags: tags ? tags.split(",").filter(tag => tag !== "totp" && theme.tagLabels[tag]) : []
                    readonly property bool selected: list.currentIndex === index
                    width: list.width
                    height: 48
                    radius: 8
                    color: selected ? theme.selection
                        : entryMouse.containsMouse ? palette.midlight : "transparent"

                    MouseArea {
                        id: entryMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: {
                            list.currentIndex = index
                            search.forceActiveFocus()
                            window.acceptSelection()
                        }
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 12

                        EntryIcon {
                            objectName: "entryIcon"
                            title: entryDelegate.title
                            source: entryDelegate.icon
                            size: 30
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            Row {
                                Layout.fillWidth: true
                                spacing: 5

                                Label {
                                    id: entryTitle
                                    width: Math.min(implicitWidth, parent.width - (entryTags.width > 0 ? entryTags.width + parent.spacing : 0))
                                    text: title || "Untitled"
                                    elide: Text.ElideRight
                                    color: palette.windowText
                                    font.pixelSize: 13
                                    font.weight: Font.DemiBold
                                }
                                Row {
                                    id: entryTags
                                    anchors.verticalCenter: entryTitle.verticalCenter
                                    spacing: 5

                                    Repeater {
                                        model: entryDelegate.shownTags

                                        Rectangle {
                                            required property string modelData
                                            readonly property color tint: theme.tagTints[modelData]
                                            objectName: "entryTag:" + modelData
                                            width: tagLabel.implicitWidth + 10
                                            height: 14
                                            radius: 4
                                            color: Qt.rgba(tint.r, tint.g, tint.b, 0.16)

                                            Label {
                                                id: tagLabel
                                                anchors.centerIn: parent
                                                text: theme.tagLabels[parent.modelData]
                                                color: parent.tint
                                                font.pixelSize: 9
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
                                color: palette.placeholderText
                                font.pixelSize: 11
                            }
                        }
                        TotpBadge {
                            visible: hasTotp
                            selected: entryDelegate.selected
                            period: totpPeriod
                            Layout.preferredWidth: 32
                            Layout.preferredHeight: 6
                        }
                    }
                }

                ScrollBar.vertical: ScrollBar {
                    id: listScroll
                    visible: list.contentHeight > list.height
                    width: visible ? 2 : 0
                    policy: ScrollBar.AsNeeded
                    contentItem: Rectangle {
                        implicitWidth: 2
                        radius: 1
                        color: translucent(palette.windowText, 0.22)
                    }
                    background: Item {}
                }
            }

            Item {
                id: emptyState
                visible: window.view === "list" && !window.unlockVisible && !window.loading && entries.count === 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 64 : 0

                ColumnLayout {
                    anchors.centerIn: parent
                    spacing: 3

                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: window.allEntries.length === 0 ? "No entries yet"
                            : search.text.length > 0 ? "No matching entries"
                            : "Nothing in this group yet"
                        color: palette.windowText
                        font.pixelSize: 12
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: window.allEntries.length === 0 ? "Ctrl+N adds the first one"
                            : search.text.length > 0 && window.currentGroup ? window.elsewhere()
                            : search.text.length > 0 ? "Try another search"
                            : "Ctrl+N adds one here"
                        color: palette.placeholderText
                        font.pixelSize: 10
                    }
                }
            }

            Item {
                id: loadingState
                visible: window.view === "list" && !window.unlockVisible && window.loading && entries.count === 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 64 : 0

                RowLayout {
                    anchors.centerIn: parent
                    spacing: 8

                    BusyIndicator {
                        running: loadingState.visible
                        Layout.preferredWidth: 20
                        Layout.preferredHeight: 20
                    }
                    Label {
                        text: "Loading…"
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                }
            }

            Rectangle {
                id: statusPanel
                visible: window.status.length > 0 && !loadingState.visible
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? statusText.implicitHeight + 16 : 0
                radius: 7
                color: window.statusError ? translucent(window.errorColor, 0.08) : translucent(palette.windowText, 0.035)

                Label {
                    id: statusText
                    anchors.left: parent.left
                    anchors.right: undoButton.left
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 10
                    anchors.rightMargin: 8
                    text: window.status
                    color: window.statusError ? window.errorColor : palette.placeholderText
                    font.pixelSize: 10
                    wrapMode: Text.WordWrap
                }
                OverlayButton {
                    id: undoButton
                    objectName: "undoButton"
                    visible: window.undoAvailable
                    anchors.right: parent.right
                    anchors.rightMargin: 4
                    anchors.verticalCenter: parent.verticalCenter
                    variant: "quiet"
                    fontSize: 10
                    text: "Undo"
                    onClicked: window.undoRequested()
                }
            }

            GridLayout {
                id: helpGrid
                visible: window.helpVisible
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? implicitHeight : 0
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
                        radius: 8
                        opacity: window.loading ? 0.5 : 1
                        color: hintMouse.pressed ? palette.mid : hintMouse.containsMouse ? palette.midlight : palette.base

                        Label {
                            anchors.left: parent.left
                            anchors.leftMargin: 10
                            anchors.right: keys.left
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            text: hint.modelData.label
                            elide: Text.ElideRight
                            color: palette.windowText
                            font.pixelSize: 11
                        }
                        Rectangle {
                            id: keys
                            anchors.right: parent.right
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            width: keyText.implicitWidth + 12
                            height: 22
                            radius: 6
                            color: palette.window
                            border.width: 1
                            border.color: palette.mid

                            Label {
                                id: keyText
                                anchors.centerIn: parent
                                text: hint.modelData.keys
                                color: palette.placeholderText
                                font.pixelSize: 10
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

            OverlayButton {
                id: unlockButton
                objectName: "unlockButton"
                variant: "primary"
                visible: window.unlockVisible && window.vaultExists
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                enabled: masterPassword.text.length > 0 && !window.loading
                onClicked: window.requestUnlock()

                contentItem: Item {
                    implicitWidth: unlockRow.implicitWidth
                    implicitHeight: unlockRow.implicitHeight

                    Row {
                    id: unlockRow
                    anchors.centerIn: parent
                    spacing: 7

                    BusyIndicator {
                        visible: window.loading
                        running: visible
                        width: 17
                        height: 17
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: window.loading ? "Unlocking…" : "Unlock Tessera"
                        color: unlockButton.enabled || window.loading ? palette.highlightedText : palette.placeholderText
                        font.pixelSize: 11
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
    Shortcut { sequence: "Ctrl+0"; onActivated: window.chooseSms("type") }
    Shortcut { sequence: "Ctrl+Alt+0"; onActivated: window.chooseSms("copy") }
    Shortcut { sequence: "Ctrl+Alt+C"; enabled: window.view === "details"; onActivated: entryDetails.copyPrimary() }
    Shortcut { sequence: "Ctrl+Alt+T"; enabled: window.view === "details"; onActivated: window.copyDetailsTotp() }
    Shortcut { sequence: "Ctrl+Return"; onActivated: window.primaryEnter() }
    Shortcut { sequence: "Ctrl+Enter"; onActivated: window.primaryEnter() }
    Shortcut { sequence: "Ctrl+N"; onActivated: window.newAction() }
    Shortcut { sequence: "Ctrl+D"; onActivated: window.detailsAction() }
    Shortcut { sequence: "Ctrl+E"; enabled: window.view === "details" || window.view === "list"; onActivated: window.view === "details" ? window.editDetails() : window.startEdit(window.currentEntry()) }
    Shortcut { sequence: "Return"; enabled: window.view === "details"; onActivated: window.detailsEnter() }
    Shortcut { sequence: "Enter"; enabled: window.view === "details"; onActivated: window.detailsEnter() }
    Shortcut { sequence: "Return"; enabled: window.view === "groups" && !groupManager.creatingNew && !groupManager.editingPath; onActivated: groupManager.activate() }
    Shortcut { sequence: "Enter"; enabled: window.view === "groups" && !groupManager.creatingNew && !groupManager.editingPath; onActivated: groupManager.activate() }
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
    Shortcut { sequence: "Ctrl+G"; onActivated: window.generateAction() }
    Shortcut { sequence: "Ctrl+Alt+G"; enabled: window.view === "generated"; onActivated: generatedView.settingsOpen = !generatedView.settingsOpen }
    Shortcut { sequence: "Ctrl+W"; enabled: window.view === "editor"; onActivated: window.requestDiscard() }
    Shortcut { sequence: "Ctrl+H"; enabled: window.unlockVisible; onActivated: window.showMasterPassword = !window.showMasterPassword }
    Shortcut { sequence: "Ctrl+L"; onActivated: window.lockRequested() }
    Shortcut { sequence: "Delete"; onActivated: window.deleteAction() }
    Shortcut { sequence: "Ctrl+P"; enabled: window.view === "list"; onActivated: window.showGenerated() }
    Shortcut { sequence: "Ctrl+I"; enabled: window.view === "list"; onActivated: window.showImportExport() }
    Shortcut { sequence: "Ctrl+Shift+A"; enabled: window.view === "list"; onActivated: window.showActivity() }
    Shortcut { sequence: "Ctrl+R"; enabled: window.view === "generated"; onActivated: window.requestFreshPassword() }
    Shortcut { sequence: "Ctrl+S"; enabled: window.view === "generated"; onActivated: generatedView.save() }
    Shortcut { sequence: "Return"; enabled: window.view === "generated"; onActivated: generatedView.deleteId ? generatedView.deleteCurrent() : generatedView.use("type") }
    Shortcut { sequence: "Enter"; enabled: window.view === "generated"; onActivated: generatedView.deleteId ? generatedView.deleteCurrent() : generatedView.use("type") }
    Shortcut { sequence: "Ctrl+H"; enabled: window.view === "generated"; onActivated: generatedView.revealed = !generatedView.revealed }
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
    Shortcut {
        sequence: "Escape"
        onActivated: window.escapeAction()
    }
}
