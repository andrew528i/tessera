import QtCore
import QtQuick
import dev.panzer.tessera.desktop

Overlay {
    id: overlay
    sshKeys: backend.sshKeys
    generatorLengths: JSON.parse(backend.generatorLengths)
    searchEntries: (candidates, query) => JSON.parse(backend.searchEntries(JSON.stringify(candidates), query))
    typedValue: (name, text) => backend.typedValue(name, text)
    typedShown: (name, value) => backend.typedShown(name, value)
    cardFace: (number, url, tile) => JSON.parse(backend.cardFace(number, url, tile))

    onUnlockRequested: password => backend.unlock(password)
    onLockRequested: backend.lock()
    onCloseRequested: backend.close()
    onSearchAccepted: text => backend.rememberSearch(text)
    onSearchEdited: text => backend.rememberSearch(text)
    onValueSelected: (path, field, action, totpPeriod) => backend.selectValue(path, field, action, totpPeriod)
    onCopyValueRequested: (value, message, validUntil, sensitive) => backend.copyValue(value, message, validUntil, sensitive)
    onUrlOpenRequested: url => backend.openUrl(url)
    onDetailsRequested: (path, hasTotp, silent, totpPeriod) => backend.loadDetails(path, hasTotp, silent, totpPeriod)
    onEditRequested: path => backend.editEntry(path)
    onEditorTotpCaptureRequested: backend.captureEditorTotp()
    onTotpImportRequested: (path, uri) => backend.importTotpIntoEntry(path, uri)
    onEntryDeleteRequested: path => backend.deleteEntry(path)
    onPasskeyExportRequested: (path, password, file) => backend.exportPasskey(path, password, file)
    onGroupCreateRequested: path => backend.createGroup(path)
    onGroupRenameRequested: (oldPath, newPath) => backend.renameGroup(oldPath, newPath)
    onGroupDeleteRequested: path => backend.deleteGroup(path)
    onSaveEntryRequested: request => backend.saveEntry(JSON.stringify(request))
    onSmsCodeSelected: (code, action) => backend.selectSms(code, action)
    onGeneratedRequested: backend.loadGenerated()
    onFreshPasswordRequested: (style, length) => backend.freshPassword(style, length)
    onGeneratedUseRequested: (id, password, place, action) => backend.useGenerated(id, password, place, action)
    onGeneratedForgetRequested: id => backend.forgetGenerated(id)
    onImportPreviewRequested: (path, password, keyFile) => backend.previewImport(path, password, keyFile)
    onImportRequested: (path, password, keyFile, placement, group) => backend.importFile(path, password, keyFile, placement, group)
    onActivityRequested: backend.loadActivity()
    onUndoPreviewRequested: id => backend.undoPreview(id)
    onUndoImportRequested: id => backend.undoImport(id)
    onExportPreviewRequested: (format, password) => backend.exportPreview(format, password)
    onExportRequested: (format, password, path) => backend.exportFile(format, password, path)
    onGenerateRequested: (style, length) => backend.generatePassword(style, length)
    onPanelHeightChanged: backend.fitPanel(panelHeight)
    onWidthChanged: backend.fitPanel(panelHeight)

    Backend {
        id: backend
        windowVisible: overlay.visible
        windowView: overlay.view
        windowStatus: overlay.status

        onHideRequested: overlay.hide()
        onOpenRequested: search => overlay.openOverlay(search)
        onTargetContextChanged: (caption, resourceClass, desktopFileName) => overlay.setTargetContext(caption, resourceClass, desktopFileName)
        onUnlockShown: overlay.showUnlock()
        onSecretsCleared: overlay.clearSecrets()
        onEntriesReady: (entries, groups) => overlay.setEntries(JSON.parse(entries), JSON.parse(groups))
        onErrorShown: message => overlay.showError(message)
        onStatusShown: message => overlay.showStatus(message)
        onSmsCodesReady: codes => overlay.setSmsCodes(JSON.parse(codes))
        onGeneratedReady: items => overlay.setGeneratedPasswords(JSON.parse(items))
        onFreshPasswordReady: password => overlay.setFreshPassword(password)
        onTotpImportStarted: uri => overlay.beginTotpImport(uri)
        onDetailsReady: (path, fields, attachments, totp, validUntil) => overlay.setDetails(path, JSON.parse(fields), JSON.parse(attachments), totp, validUntil)
        onDetailsTotpReady: (path, totp, validUntil) => overlay.setDetailsTotp(path, totp, validUntil)
        onEditorValuesReady: (path, values, snapshot) => overlay.setEditorValues(path, JSON.parse(values), snapshot)
        onEditorTotpReady: uri => overlay.setEditorTotp(uri)
        onEntrySaved: path => overlay.entrySaved(path)
        onMutationDone: message => overlay.mutationFinished(message)
        onPasswordGenerated: password => overlay.generatedPassword(password)
        onWebsiteIconReady: (site, icon, quality) => overlay.setWebsiteIcon(site, icon, quality)
        onLoadingAssigned: loading => overlay.loading = loading
        onStatusAssigned: status => overlay.status = status
        onStatusErrorAssigned: error => overlay.statusError = error
        onUnlockVisibleAssigned: visible => overlay.unlockVisible = visible
        onImportPreviewReady: preview => overlay.setImportPreview(JSON.parse(preview))
        onImportFinished: report => overlay.importFinished(JSON.parse(report))
        onActivityReady: activity => overlay.setActivity(JSON.parse(activity))
        onUndoPreviewReady: preview => overlay.setUndoPreview(JSON.parse(preview))
        onExportLost: losses => overlay.setExportLosses(JSON.parse(losses))
        onExportDone: message => overlay.exportFinished(message)
    }

    Settings {
        location: StandardPaths.writableLocation(StandardPaths.AppConfigLocation) + "/settings.ini"
        category: "generator"
        property alias style: overlay.generatorStyle
        property alias length: overlay.generatorLength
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
