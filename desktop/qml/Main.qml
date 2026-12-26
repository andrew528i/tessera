import QtCore
import QtQuick
import dev.panzer.tessera.desktop
import "Theme.js" as ThemeJs

Item {
    id: root
    property int lastRequest: 0
    property var waitingEntries: null

    function nextRequest() {
        lastRequest += 1
        return lastRequest
    }

    function phrases() {
        return {
            "tray.locked": qsTr("Tessera is locked"),
            "tray.no-vault": qsTr("This computer has no vault yet"),
            "tray.unlocked": qsTr("Unlocked"),
            "tray.synced": qsTr("Unlocked · synced {ago}"),
            "tray.never-synced": qsTr("Unlocked · not synced yet"),
            "tray.sync-failed": qsTr("Sync failed - {reason}"),
            "tray.offline": qsTr("{reason} is offline · synced {ago}"),
            "tray.offline-many": qsTr("Some devices are offline · synced {ago}"),
            "tray.recovery": qsTr("Action needed - recover your changes"),
            "tray.tooltip-locked": qsTr("Tessera - locked"),
            "tray.tooltip-no-vault": qsTr("Tessera - not set up yet"),
            "tray.tooltip-unlocked": qsTr("Tessera - unlocked"),
            "tray.tooltip-synced": qsTr("Tessera - unlocked · synced {ago}"),
            "tray.tooltip-sync-failed": qsTr("Tessera - sync failed: {reason}"),
            "tray.tooltip-offline": qsTr("Tessera - {reason} is offline · synced {ago}"),
            "tray.tooltip-offline-many": qsTr("Tessera - some devices are offline · synced {ago}"),
            "tray.tooltip-recovery": qsTr("Tessera - recovery needed"),
            "tray.open": qsTr("Open Tessera"),
            "tray.generate": qsTr("Generate password"),
            "tray.sync": qsTr("Sync now"),
            "tray.lock": qsTr("Lock"),
            "tray.unlock": qsTr("Unlock…"),
            "tray.setup": qsTr("Set up Tessera…"),
            "tray.devices": qsTr("Devices…"),
            "tray.settings": qsTr("Settings…"),
            "tray.quit": qsTr("Quit Tessera"),
            "time.just-now": qsTr("just now"),
            "time.minutes-ago": qsTr("{n} min ago"),
            "time.hours-ago": qsTr("{n} h ago"),
            "time.days-ago": qsTr("{n} d ago")
        }
    }

    function systemDarkNow() {
        if (backend.systemScheme) {
            return backend.systemScheme === "dark"
        }
        if (typeof Qt.styleHints === "undefined" || !Qt.styleHints) {
            return true
        }
        return Qt.styleHints.colorScheme !== Qt.ColorScheme.Light
    }

    function applyTheme(settings) {
        const state = ThemeJs.state()
        const mode = (settings && settings.theme) ? settings.theme : "system"
        const systemDark = systemDarkNow()
        if (state.mode !== mode) {
            state.mode = mode
        }
        if (state.systemDark !== systemDark) {
            state.systemDark = systemDark
        }
        if (backend.applyThemeDark) {
            backend.applyThemeDark(state.dark)
        }
    }

    function applyMotion() {
        const state = ThemeJs.state()
        if (state.reducedMotion !== backend.reducedMotion) {
            state.reducedMotion = backend.reducedMotion
        }
    }

    function applySettings() {
        const settings = JSON.parse(backend.settingsJson())
        applyTheme(settings)
        if (overlay.generatorStyle !== settings.generatorStyle) {
            overlay.generatorStyle = settings.generatorStyle
        }
        if (overlay.generatorLength !== settings.generatorLength) {
            overlay.generatorLength = settings.generatorLength
        }
        if (overlay.clipboardSeconds !== settings.clipboardSeconds) {
            overlay.clipboardSeconds = settings.clipboardSeconds
        }
    }

    function applyStatus() {
        const status = JSON.parse(backend.statusJson())
        overlay.vaultExists = !status.known || status.vault
        overlay.hiddenSpace = status.hidden === true
        overlay.undoAvailable = backend.undoAvailable
        mainWindow.reloadStatus()
        mainWindow.reloadSettings()
    }

    Component.onCompleted: {
        ThemeJs.state().keyboard = false
        backend.loadPhrases(JSON.stringify(phrases()))
        applySettings()
        applyMotion()
        applyStatus()
        backend.requestStatus()
    }

    Connections {
        target: typeof Qt.styleHints !== "undefined" ? Qt.styleHints : null
        ignoreUnknownSignals: true
        function onColorSchemeChanged() { root.applySettings() }
    }

    Connections {
        target: backend
        function onSettingsChanged() {
            backend.loadPhrases(JSON.stringify(root.phrases()))
            root.applySettings()
            mainWindow.reloadSettings()
        }
        function onStatusChanged() {
            root.applyStatus()
        }
        function onSystemSchemeChanged() {
            root.applySettings()
        }
        function onReducedMotionChanged() {
            root.applyMotion()
        }
        function onScreenReady(screen, data) {
            const parsed = JSON.parse(data)
            if (screen === "detailsError") {
                overlay.setDetailsError(parsed.path || "", parsed.error || "")
            } else if (screen === "editorError") {
                overlay.editorLoadFailed(parsed.path || "")
            } else if (screen === "editorConflict") {
                if (parsed.editor === "quick") {
                    overlay.requestEditorReload(false)
                }
            } else if (screen === "history") {
                overlay.setHistory(parsed)
            } else if (screen === "historyVersion") {
                overlay.setHistoryVersion(parsed)
            }
            mainWindow.handleScreen(screen, parsed)
        }
        function onUndoAvailableChanged() {
            overlay.undoAvailable = backend.undoAvailable
        }
        function onTypingFailed(message, offerCopy, secret, permission) {
            overlay.offerCopy(message, offerCopy, secret, permission)
        }
        function onCopyWithdrawn() {
            overlay.copyOffer = false
        }
        function onErrorShown(message) {
            mainWindow.wizardBusy = false
            mainWindow.wizardError = message
            mainWindow.lastError = message
            if (mainWindow.recoverOpen) {
                mainWindow.recoverError = message
            }
            if (message.length > 0 && (overlay.visible || !mainWindow.visible)) {
                overlay.showError(message)
            }
        }
        function onThrottledAssigned(seconds, message) {
            const started = seconds > 0 && !mainWindow.throttled
            mainWindow.throttled = seconds > 0
            mainWindow.throttleSeconds = seconds
            mainWindow.throttleMessage = message
            overlay.setThrottled(seconds, message)
            if (started) {
                mainWindow.wizardBusy = false
                mainWindow.lastError = ""
                if (overlay.visible || !mainWindow.visible) {
                    overlay.showError(message)
                }
            }
        }
        function onStatusShown(message) {
            if (mainWindow.visible) {
                mainWindow.showMessage(message, false)
            }
            if (overlay.visible || !mainWindow.visible) {
                overlay.showStatus(message)
            }
        }
        function onDuplicateEntry(editor, path, message) {
            if (editor === "quick") {
                overlay.showDuplicate(path, message)
            } else {
                mainWindow.showDuplicate(path, message)
            }
        }
        function onEntrySaved(editor, path) {
            if (editor === "main") {
                mainWindow.editorSaved(path)
            }
        }
        function onEntrySavedOpen(editor, path) {
            if (editor === "main") {
                mainWindow.editorSaved(path)
            }
        }
        function onTotpOfferReady(offer) {
            mainWindow.showTotpOffer(JSON.parse(offer))
        }
        function onMutationDone(message) {
            mainWindow.mutationFinished(message)
            mainWindow.wizardBusy = false
            if (mainWindow.recoverOpen) {
                mainWindow.recoverOpen = false
                mainWindow.recoverError = ""
            }
        }
        function onOpenImport(path) {
            mainWindow.openImport(path)
        }
        function onSearchReady() {
            overlay.searchFinished()
        }
    }

    Overlay {
        id: overlay
        sshKeys: backend.sshKeys
        generatorLengths: JSON.parse(backend.generatorLengths)
        importSources: JSON.parse(backend.importSources())
        searchEntries: (candidates, query) => JSON.parse(backend.searchEntries(JSON.stringify(candidates), query))
        setInputRegion: (x, y, width, height) => backend.setQuickInputRegion(x, y, width, height)
        typedValue: (name, text) => backend.typedValue(name, text)
        typedShown: (name, value) => backend.typedShown(name, value)
        totpReplacement: (oldValue, newValue, site) => backend.totpReplacement(oldValue, newValue, site)
        fieldProblem: (name, value) => backend.fieldProblem(name, value)
        cardFace: (number, url, tile) => JSON.parse(backend.cardFace(number, url, tile))
        wifiNetwork: (title, username) => backend.wifiNetwork(title, username)
        wifiCode: (network, password) => backend.wifiCode(network, password)
        renderMarkdown: (text, link, code) => JSON.parse(backend.markdown(text, link, code))
        looksMarkdown: text => backend.looksMarkdown(text)
        listEdit: (text, cursor) => JSON.parse(backend.continueList(text, cursor))
        highlightMarkdown: (document, colors) => backend.highlightMarkdown(document, colors)
        searchBusy: () => backend.searchBusy()
        fileExists: path => backend.fileExists(path)
        nextRequest: () => root.nextRequest()
        desktopReportsFocus: backend.desktopReportsFocus

        onGeneratorStyleChanged: backend.setGenerator(overlay.generatorStyle, overlay.generatorLength)
        onGeneratorLengthChanged: backend.setGenerator(overlay.generatorStyle, overlay.generatorLength)
        onUnlockRequested: password => backend.unlock(password)
        onLockRequested: backend.lock()
        onCloseRequested: reason => backend.close(reason)
        onSetupRequested: backend.openMain("welcome")
        onUndoRequested: backend.undo()
        onCopyOfferAccepted: backend.acceptCopyOffer()
        onPermissionSettingsRequested: backend.openPermission("accessibility")
        onSearchAccepted: text => backend.rememberSearch(text)
        onSearchEdited: text => backend.rememberSearch(text)
        onValueSelected: (path, field, action, totpPeriod) => backend.selectValue(path, field, action, totpPeriod)
        onCopyValueRequested: (value, message, validUntil, sensitive) => backend.copyValue(value, message, validUntil, sensitive)
        onUrlOpenRequested: url => backend.openUrl(url)
        onDetailsRequested: (path, hasTotp, silent, totpPeriod) => backend.loadDetails(path, hasTotp, silent, totpPeriod)
        onHistoryRequested: path => backend.loadHistory(path)
        onHistoryVersionRequested: (path, version) => backend.loadHistoryVersion(path, version)
        onVersionRestoreRequested: (path, version, message) => backend.revertVersion(path, version, message)
        onEditRequested: path => backend.editEntry(path)
        onEditorTotpCaptureRequested: (path, site, oldTotp) => backend.captureEditorTotp("quick", path, site, oldTotp)
        onEditorTotpDiscardedRequested: path => backend.discardEditorTotp("quick", path)
        onTotpImportRequested: (path, uri) => backend.importTotpIntoEntry(path, uri)
        onTotpReofferRequested: uri => backend.reofferTotp(uri)
        onEditorStateRequested: (open, path) => backend.noteEditor("quick", open, path)
        onEntryDeleteRequested: path => backend.deleteEntries(JSON.stringify([path]))
        onOpenInMainRequested: path => backend.openEntryInMain(path)
        onPasskeyExportRequested: (path, credential, password, file) => backend.exportPasskey(path, credential, password, file)
        onPasskeyNameRequested: (path, credential, label) => backend.namePasskey(path, credential, label)
        onPasskeyRemoveRequested: (path, credential, site) => backend.removePasskey(path, credential, site)
        onTaskMarkRequested: (path, revision, line, done, label) => backend.markTask(path, revision, line, done, label)
        onGroupCreateRequested: path => backend.createGroup(path)
        onGroupRenameRequested: (oldPath, newPath) => backend.renameGroup(oldPath, newPath)
        onGroupDeleteRequested: (path, target) => backend.deleteGroup(path, target)
        onSaveEntryRequested: request => backend.saveEntryFrom("quick", JSON.stringify(request))
        onSmsCodeSelected: (code, action) => backend.selectSms(code, action)
        onGeneratedRequested: backend.loadGenerated()
        onFreshPasswordRequested: (style, length) => backend.freshPassword(style, length)
        onGeneratedUseRequested: (id, password, place, action) => backend.useGenerated(id, password, place, action)
        onGeneratedForgetRequested: id => backend.forgetGenerated(id)
        onImportPreviewRequested: (path, password, keyFile, request) => backend.previewImport(path, password, keyFile, request)
        onImportRowRequested: (path, password, keyFile, key) => backend.previewImportRow(path, password, keyFile, key)
        onVerifyRequested: password => backend.verifyPassword(password)
        onImportRequested: (path, password, keyFile, placement, group, request) => backend.importFile(path, password, keyFile, placement, group, request)
        onActivityRequested: backend.loadActivity()
        onUndoPreviewRequested: id => backend.undoPreview(id)
        onUndoImportRequested: id => backend.undoImport(id)
        onExportRequested: (password, path, request) => backend.exportFile(password, path, request)
        onFileChooseRequested: (kind, title, name, request) => backend.chooseFile(kind, title, name, request)
        onActivity: backend.touch()
        onGenerateRequested: (style, length) => backend.generatePassword(style, length)
    }

    MainWindow {
        id: mainWindow
        objectName: "mainWindowObject"
        api: backend
        nextRequest: () => root.nextRequest()
    }

    Backend {
        id: backend
        windowVisible: overlay.visible
        windowActive: overlay.active
        windowStatus: overlay.status

        onHideRequested: overlay.hide()
        onQuickDeactivated: overlay.focusLost("another window became active")
        onOpenRequested: search => {
            if (root.waitingEntries) {
                const waiting = root.waitingEntries
                root.waitingEntries = null
                const highlighted = { "path": overlay.rememberedEntryPath, "time": overlay.rememberedEntryTime }
                overlay.setEntries(waiting.entries, waiting.groups)
                overlay.rememberedEntryPath = highlighted.path
                overlay.rememberedEntryTime = highlighted.time
            }
            overlay.openOverlay(search)
        }
        onTargetContextChanged: (caption, resourceClass, desktopFileName) => overlay.setTargetContext(caption, resourceClass, desktopFileName)
        onUnlockShown: {
            overlay.showUnlock()
            mainWindow.reloadStatus()
        }
        onSecretsCleared: {
            root.waitingEntries = null
            overlay.clearSecrets()
            mainWindow.clearSecrets()
        }
        onDraftsForgotten: overlay.forgetDraft()
        onEntriesReady: (entries, groups) => {
            const parsedEntries = JSON.parse(entries)
            const parsedGroups = JSON.parse(groups)
            if (overlay.visible) {
                overlay.setEntries(parsedEntries, parsedGroups)
            } else {
                root.waitingEntries = { "entries": parsedEntries, "groups": parsedGroups }
            }
            mainWindow.setEntries(parsedEntries, parsedGroups)
        }
        onErrorShown: message => { if (overlay.visible || !mainWindow.visible) overlay.showError(message) }
        onSmsCodesReady: codes => overlay.setSmsCodes(JSON.parse(codes))
        onGeneratedReady: items => overlay.setGeneratedPasswords(JSON.parse(items))
        onFreshPasswordReady: password => overlay.setFreshPassword(password)
        onDetailsReady: (path, fields, attachments, totp, validUntil) => {
            const parsedFields = JSON.parse(fields)
            overlay.setDetails(path, parsedFields, JSON.parse(attachments), totp, validUntil)
            mainWindow.setDetails(path, parsedFields, JSON.parse(attachments), totp, validUntil)
        }
        onDetailsTotpReady: (path, totp, validUntil) => {
            overlay.setDetailsTotp(path, totp, validUntil)
            mainWindow.setDetails(path, mainWindow.detailsFields, mainWindow.detailsAttachments, totp, validUntil)
        }
        onEditorValuesReady: (path, values, protectedList, snapshot, options) => {
            const parsed = JSON.parse(values)
            const protectedNames = JSON.parse(protectedList)
            const parsedOptions = JSON.parse(options)
            overlay.setEditorValues(path, parsed, snapshot, protectedNames, parsedOptions)
            mainWindow.setEditorValues(path, parsed, snapshot, protectedNames, parsedOptions)
        }
        onEditorTotpReady: (editor, path, uri, replace, oldAccount, newAccount, site) => {
            if (editor === "main") {
                mainWindow.setEditorTotp(path, uri, replace, oldAccount, newAccount, site)
            } else if (editor === "quick") {
                overlay.setEditorTotp(path, uri, replace, oldAccount, newAccount, site)
            }
        }
        onEntrySaved: (editor, path) => { if (editor === "quick") overlay.entrySaved(path) }
        onEntrySavedOpen: (editor, path) => { if (editor === "quick") overlay.entrySaved(path, true) }
        onMutationDone: message => overlay.mutationFinished(message)
        onPasswordGenerated: password => { if (!mainWindow.takeGenerated(password)) overlay.generatedPassword(password) }
        onWebsiteIconReady: (site, icon, quality) => { if (overlay.visible) overlay.setWebsiteIcon(site, icon, quality) }
        onLoadingAssigned: loading => { overlay.loading = loading; mainWindow.loading = loading }
        onStatusAssigned: status => overlay.status = status
        onStatusErrorAssigned: error => overlay.statusError = error
        onUnlockVisibleAssigned: visible => overlay.unlockVisible = visible
        onOpenGenerated: overlay.showGenerated()
        onImportRowReady: details => {
            try {
                const parsed = JSON.parse(details)
                overlay.setImportRowDetails(parsed)
                mainWindow.setImportRowDetails(parsed)
            } catch (error) {
                console.warn(error)
            }
        }
        onPasswordChecked: (ok, message) => {
            overlay.setPasswordChecked(ok, message)
            mainWindow.setPasswordChecked(ok, message)
        }
        onImportPreviewReady: (preview, request) => {
            const parsed = JSON.parse(preview)
            overlay.setImportPreview(parsed, request)
            mainWindow.setImportPreview(parsed, request)
        }
        onImportFinished: (report, request) => {
            const parsed = JSON.parse(report)
            overlay.importFinished(parsed, request)
            mainWindow.setImportReport(parsed, request)
        }
        onImportFailed: (message, kind, request) => {
            mainWindow.importFailed(message, kind, request)
            overlay.importFailed(message, kind, request)
        }
        onExportFailed: (message, kind, request) => {
            mainWindow.exportFailed(message, kind, request)
            overlay.exportFailed(message, kind, request)
        }
        onActivityReady: (activity, device) => {
            const parsed = JSON.parse(activity)
            overlay.setActivity(parsed, device)
            mainWindow.setActivity(parsed, device)
        }
        onActivityFailed: (id, message) => {
            const quick = overlay.activityFailed(id, message)
            const main = mainWindow.activityFailed(id, message)
            if (quick || main) {
                return
            }
            if (overlay.visible || !mainWindow.visible) {
                overlay.showError(message)
            } else {
                mainWindow.showMessage(message, true)
            }
        }
        onUndoPreviewReady: (id, preview) => {
            const parsed = JSON.parse(preview)
            overlay.setUndoPreview(id, parsed)
            mainWindow.setUndoPreview(id, parsed)
        }
        onImportUndone: id => {
            overlay.setImportUndone(id)
            mainWindow.setImportUndone(id)
        }
        onExportDone: (message, request) => {
            overlay.exportFinished(message, request)
            mainWindow.exportFinished(message, request)
        }
        onFileChosen: (request, path, error) => {
            overlay.setFileChosen(request, path, error)
            mainWindow.setFileChosen(request, path, error)
        }
    }

    Timer {
        interval: 3000
        repeat: true
        running: overlay.visible
        onTriggered: backend.loadCodes()
    }

    Timer {
        interval: 60000
        repeat: true
        running: true
        onTriggered: backend.checkInactivity()
    }

    Timer {
        interval: 30000
        repeat: true
        running: true
        onTriggered: backend.handOverToNewerInstall()
    }
}
