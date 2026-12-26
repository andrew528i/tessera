import QtQuick

QtObject {
    id: fake
    property bool mainVisible: true
    property string mainSection: "passwords"
    property bool undoAvailable: false
    property string systemScheme: "light"
    property bool appliedThemeDark: false
    property bool sshKeys: false
    property string generatorLengths: "{\"words\":{\"from\":4,\"to\":8,\"initial\":4},\"pin\":{\"from\":4,\"to\":12,\"initial\":6},\"letters\":{\"from\":8,\"to\":64,\"initial\":20},\"symbols\":{\"from\":8,\"to\":64,\"initial\":20}}"
    property var prefs: ({
        "shortcut": "Super+Shift+P",
        "shortcutManaged": false,
        "shortcutBackend": "portal",
        "shortcutState": "bound",
        "shortcutActive": "Super+Shift+P",
        "shortcutReason": "",
        "shortcutConfigurable": false,
        "autostart": false,
        "autostartManaged": false,
        "trayIcon": true,
        "sidebarNarrow": false,
        "language": "system",
        "setupDone": true,
        "closedSteps": [],
        "backgroundNotified": true,
        "lockAfter": 1440,
        "lockOnScreenLock": true,
        "clipboardSeconds": 15,
        "generatorStyle": "strong",
        "generatorLength": 20,
        "websiteIcons": true,
        "theme": "system",
        "vault": true,
        "listening": "",
        "recovery": false
    })
    property var info: ({
        "known": true,
        "vault": true,
        "unlocked": true,
        "devices": 2,
        "listening": "",
        "lastSync": 1999950000000,
        "syncError": "",
        "recovery": false,
        "newerFormat": false,
        "syncing": false,
        "now": 2000000000000
    })
    property var calls: []
    property var existingFiles: []
    signal importRowReady(string details)
    signal searchReady()
    signal passwordChecked(bool ok, string message)
    signal hiddenSpaceFinished(bool ok, string message)
    property bool tray: true
    property string nextTotpReplacement: ""
    property var sources: [
        { "id": "tessera", "origin": "file", "path": "" },
        { "id": "keepassxc", "origin": "file", "path": "" },
        { "id": "1password", "origin": "file", "path": "" },
        { "id": "bitwarden", "origin": "file", "path": "" },
        { "id": "chrome", "origin": "file", "path": "" },
        { "id": "firefox", "origin": "file", "path": "" },
        { "id": "apple", "origin": "file", "path": "" }
    ]

    function record(name, args) {
        fake.calls.push([name].concat(args || []))
    }
    function last(name) {
        for (let index = fake.calls.length - 1; index >= 0; --index) {
            if (fake.calls[index][0] === name) {
                return fake.calls[index]
            }
        }
        return null
    }
    function count(name) {
        return fake.calls.filter(call => call[0] === name).length
    }
    function settingsJson() { return JSON.stringify(fake.prefs) }
    property var granted: []
    function permissionsJson() { return JSON.stringify(fake.granted) }
    function openPermission(id) { record("openPermission", [id]) }
    function statusJson() { return JSON.stringify(fake.info) }
    function importSources() { return JSON.stringify(fake.sources) }
    function trayAvailable() { return fake.tray }
    property var noteMatches: []
    property bool searchPending: false
    function searchBusy() { return fake.searchPending }
    function searchEntries(candidates, query) {
        const parsed = JSON.parse(candidates)
        record("searchEntries", [query, parsed.map(entry => entry.path)])
        return JSON.stringify(parsed.map((entry, index) => index).filter(index => parsed[index].title.toLowerCase().indexOf(query.toLowerCase()) >= 0 || fake.noteMatches.indexOf(parsed[index].path) >= 0))
    }
    function markdown(text, link, code) {
        record("markdown", [text, link, code])
        const links = []
        const blocks = text.split("\n").map((line, at) => [line, at]).filter(([line]) => line.trim().length > 0).map(([line, at]) => {
            const found = /^(.*)\[(.+)\]\((.+)\)(.*)$/.exec(line)
            if (found) {
                links.push({ "target": found[3], "shown": found[3], "open": /^https?:\/\//.test(found[3]) })
                return { "kind": "paragraph", "html": found[1] + "<a href=\"" + (links.length - 1) + "\">" + found[2] + "</a>" + found[4], "text": line }
            }
            if (line.startsWith("# ")) {
                return { "kind": "heading", "level": 1, "html": line.slice(2), "text": line.slice(2) }
            }
            if (line.startsWith("- [")) {
                return { "kind": "list", "items": [{ "html": line.slice(6), "text": line.slice(6), "checked": line[3] === "x", "level": 0, "marker": "", "line": at }] }
            }
            return { "kind": "paragraph", "html": line, "text": line }
        })
        return JSON.stringify({ "blocks": blocks, "links": links, "plain": text.replace(/[#*]/g, "").trim(), "tooLarge": text.length > 60000 })
    }
    function looksMarkdown(text) { return /^(# |- )|\*\*/m.test(text) }
    function continueList(text, cursor) { record("continueList", [text, cursor]); return "{}" }
    function highlightMarkdown(document, colors) {}
    function typedValue(name, text) { return text }
    function typedShown(name, value) { return value }
    function fieldProblem(name, value) {
        const text = value.trim()
        if (!text) {
            return ""
        }
        if (name === "card.number") {
            if (/[^\d\s-]/.test(text)) {
                return "Card numbers contain only digits."
            }
            const digits = text.replace(/\D/g, "").length
            if (digits < 12 || digits > 19) {
                return "Card numbers have 12 to 19 digits."
            }
        }
        if (name === "card.expiry" && !/^(0[1-9]|1[0-2])\/?\d{2}$/.test(text)) {
            return "Enter the month and year, for example 08/29."
        }
        if (name === "urls") {
            const lines = text.split("\n").map(line => line.trim()).filter(line => line.length > 0)
            if (lines.some(line => /\s/.test(line))) {
                return "A website cannot contain spaces."
            }
            if (lines.some(line => line.indexOf("://") >= 0 && line.split("://").slice(1).join("://").replace(/\//g, "").length === 0)) {
                return "A website address needs a name, for example github.com."
            }
        }
        return ""
    }
    function totpReplacement(oldValue, newValue, site) { fake.record("totpReplacement", [oldValue, newValue, site]); return fake.nextTotpReplacement }
    function cardFace(number, url, tile) { return "{\"label\":\"VISA\",\"start\":\"#1a2a6c\",\"end\":\"#2f55c4\"}" }
    function wifiNetwork(title, username) { return username || (title.startsWith("Wi-Fi ") ? title.slice(6) : "") }
    function wifiCode(network, password) { fake.record("wifiCode", [network, password]); return network.length > 0 ? qrMatrix(network) : "" }
    function qrMatrix(text) {
        if (text.length === 0) return ""
        return "00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000\n00001111111001111111110110011011111110000\n00001000001001110111111011001010000010000\n00001011101001000101111010011010111010000\n00001011101001111111101000110010111010000\n00001011101000101110001000010010111010000\n00001000001010010001100111101010000010000\n00001111111010101010101010101011111110000\n00000000000001100001111001100000000000000\n00001001011010101110001010100101000000000\n00001001110000100110011000111111000010000\n00001011111101101110000111100011011010000\n00001000100100110100101101011111010100000\n00001111001111000011101001101010110010000\n00000001110000001011010111001001100010000\n00001111011001101111111010010000011100000\n00001001100100110100110111001101010100000\n00000011101101011001011001011110110010000\n00000100100011101010010000100000000000000\n00000111011010001110110000000100010110000\n00000010010101100111100101011011100110000\n00000111001010010000010001011000100110000\n00000110000000100001000010001111001010000\n00001101001011100010110101101001111010000\n00000100010010011111000111101001000000000\n00001001111011101010011001001111111110000\n00000000000011001100111111101000110010000\n00001111111001010000111010001010100100000\n00001000001010111110111011101000100100000\n00001011101000001111001011111111100110000\n00001011101011001001101000111000100110000\n00001011101001001011101010111001101010000\n00001000001001100100010001101100110000000\n00001111111010111111101101001011101100000\n00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000\n00000000000000000000000000000000000000000"
    }
    function commit() { fake.settingsChanged(); fake.statusChanged() }
    function loadDetails(path) { record("loadDetails", [path]) }
    function loadTrash() { record("loadTrash") }
    function loadHealth() { record("loadHealth") }
    function loadActivity() { record("loadActivity") }
    function loadListen() { record("loadListen") }
    function loadDevices() { record("loadDevices") }
    function loadHistory(path) { record("loadHistory", [path]) }
    function loadHistoryVersion(path, version) { record("loadHistoryVersion", [path, version]) }
    function loadGenerated() {}
    function generatePassword(style, length) { record("generatePassword", [style, length]) }
    function loadCodes() {}
    function loadPhrases(text) { record("loadPhrases", [text]) }
    function applySettings() { record("applySettings") }
    function requestStatus() { record("requestStatus") }
    function openMain(section) { mainSection = section; record("openMain", [section]) }
    function openEntryInMain(path) { record("openEntryInMain", [path]) }
    function closeMain() { mainVisible = false; record("closeMain") }
    function lock() { record("lock") }
    function unlock(password) { record("unlock", [password]) }
    function syncNow() { record("syncNow") }
    function quitApp() { record("quitApp") }
    function setShortcut(text) {
        prefs.shortcut = text
        prefs.shortcutState = text.length > 0 ? "pending" : "none"
        prefs.shortcutActive = ""
        prefs.shortcutReason = ""
        record("setShortcut", [text])
        commit()
    }
    function grabShortcutKeys(grab) { record("grabShortcutKeys", [grab]); return true }
    function configureShortcut() { record("configureShortcut") }
    function acceptCopyOffer() { record("acceptCopyOffer") }
    function setAutostart(enabled) { prefs.autostart = enabled; record("setAutostart", [enabled]); commit() }
    function setTrayIcon(enabled) { prefs.trayIcon = enabled; record("setTrayIcon", [enabled]); commit() }
    function setSidebarNarrow(narrow) { prefs.sidebarNarrow = narrow; record("setSidebarNarrow", [narrow]); commit() }
    function setLanguage(code) { prefs.language = code; record("setLanguage", [code]); commit() }
    function setLockAfter(minutes) { prefs.lockAfter = minutes; record("setLockAfter", [minutes]); commit() }
    function setLockOnScreenLock(enabled) { prefs.lockOnScreenLock = enabled; record("setLockOnScreenLock", [enabled]); commit() }
    function setClipboardSeconds(seconds) { prefs.clipboardSeconds = seconds; record("setClipboardSeconds", [seconds]); commit() }
    function setGenerator(style, length) { prefs.generatorStyle = style; prefs.generatorLength = length; record("setGenerator", [style, length]); commit() }
    function setWebsiteIcons(enabled) { prefs.websiteIcons = enabled; record("setWebsiteIcons", [enabled]); commit() }
    function setTheme(theme) { prefs.theme = theme; record("setTheme", [theme]); commit() }
    function applyThemeDark(dark) { appliedThemeDark = dark; record("applyThemeDark", [dark]) }
    function dismissSetup() { prefs.setupDone = true; record("dismissSetup"); commit() }
    function showSetup() { prefs.setupDone = false; prefs.closedSteps = []; record("showSetup"); commit() }
    function closeStep(step) { prefs.closedSteps = prefs.closedSteps.concat([step]); record("closeStep", [step]); commit() }
    function lookForExtension() { record("lookForExtension") }
    function installExtension(browser) { record("installExtension", [browser]) }
    function passwordStrength(text) { return text.length >= 20 ? 4 : text.length >= 12 ? 3 : text.length >= 10 ? 2 : 1 }
    function setListen(enabled, temporary) { record("setListen", [enabled, !!temporary]) }
    function joinStart() { record("joinStart") }
    function joinStatus() { record("joinStatus") }
    function joinRenew() { record("joinRenew") }
    function joinStop() { record("joinStop") }
    function joinLeave() { record("joinLeave") }
    function joinLink(link) { record("joinLink", [link]) }
    function firewallSeen() { record("firewallSeen") }
    function guestExpect(link) { record("guestExpect", [link]) }
    function guestAnswer(allow) { record("guestAnswer", [allow]) }
    function guestStatus() { record("guestStatus") }
    function guestStop() { record("guestStop") }
    function lookForCamera() { record("lookForCamera") }
    function openCamera(source) { record("openCamera", [source]) }
    function closeCamera() { record("closeCamera") }
    function scannedEditorTotp(editor, path, site, oldTotp, text) { record("scannedEditorTotp", [editor, path, site, oldTotp, text]) }
    function watchDevices() { record("watchDevices") }
    function addDevice(name) { record("addDevice", [name]) }
    function renameDevice(fingerprint, name) { record("renameDevice", [fingerprint, name]) }
    function removeDevice(fingerprint) { record("removeDevice", [fingerprint]) }
    function loadBrowserRequests() { record("loadBrowserRequests") }
    function answerBrowser(code, allow) { record("answerBrowser", [code, allow]) }
    function notifyBrowser(name) { record("notifyBrowser", [name]) }
    function loadBrowsers() { record("loadBrowsers") }
    function removeBrowser(id) { record("removeBrowser", [id]) }
    function deleteEntries(paths) { record("deleteEntries", [paths]) }
    function restoreEntries(paths) { record("restoreEntries", [paths]) }
    function purgeEntry(path) { record("purgeEntry", [path]) }
    function emptyTrash(paths) { record("emptyTrash", [paths]) }
    function moveEntries(moves, previous, label) { record("moveEntries", [moves, previous, label]) }
    function moveGroup(name, index) { record("moveGroup", [name, index]) }
    function createGroup(name) { record("createGroup", [name]) }
    function createGroupAndMove(name, moves, previous) { record("createGroupAndMove", [name, moves, previous]) }
    function renameGroup(oldName, newName) { record("renameGroup", [oldName, newName]) }
    function deleteGroup(name, target) { record("deleteGroup", [name, target]) }
    function editEntry(path) { record("editEntry", [path]) }
    function saveEntry(request) { record("saveEntry", [request]) }
    function saveEntryFrom(editor, request) { record("saveEntryFrom", [editor, request]); fake.saveEntry(request) }
    function revertVersion(path, version, message) { record("revertVersion", [path, version, message]) }
    function markTask(path, revision, line, done, label) { record("markTask", [path, revision, line, done, label]) }
    function changePassword(current, fresh, confirm) { record("changePassword", [current, fresh, confirm]) }
    function createHiddenSpace(hidden, confirm) { record("createHiddenSpace", [hidden, confirm]) }
    function deleteHiddenSpace(password) { record("deleteHiddenSpace", [password]) }
    function recover(password) { record("recover", [password]) }
    function initVault(password, confirm, name, importAfter, hidden, hiddenConfirm) { record("initVault", [password, confirm, name, importAfter, hidden, hiddenConfirm]) }
    function restoreBackup(path, password, name) { record("restoreBackup", [path, password, name]) }
    function finishOnboarding() {
        info = Object.assign({}, info, { "vault": true, "unlocked": true })
        mainSection = "importExport"
        statusChanged()
        importOnboarding()
    }
    function undo() { record("undo") }
    property var copyHook: null
    function copyLink(link, message, validUntil) { record("copyLink", [link, message, validUntil]) }
    function copyValue(value, message, validUntil, sensitive) {
        record("copyValue", [value, message])
        if (copyHook) {
            copyHook()
        }
    }
    function openUrl(url) { record("openUrl", [url]) }
    function notify(message) { record("notify", [message]) }
    function markBackgroundNotified() { record("markBackgroundNotified") }
    function exportPasskey(path, credential, password, file) { record("exportPasskey", [path, credential]) }
    function namePasskey(path, credential, label) { record("namePasskey", [path, credential, label]) }
    function removePasskey(path, credential, site) { record("removePasskey", [path, credential, site]) }
    function captureEditorTotp(editor, path, site, oldTotp) { record("captureEditorTotp", [editor, path, site, oldTotp]) }
    function discardEditorTotp(editor, path) { record("discardEditorTotp", [editor, path]) }
    function noteEditor(editor, open, path) { record("noteEditor", [editor, open, path]) }
    function acceptTotpOffer() { record("acceptTotpOffer") }
    function rejectTotpOffer() { record("rejectTotpOffer") }
    function reofferTotp(uri) { record("reofferTotp", [uri]) }
    function previewImport(path, password, keyFile) { record("previewImport", [path, password, keyFile]) }
    function previewImportRow(path, password, keyFile, key) { record("previewImportRow", [path, password, keyFile, key]) }
    function fileExists(path) { return (!fake.existingFiles ? [] : fake.existingFiles).indexOf(path) >= 0 }
    function verifyPassword(password) { record("verifyPassword", [password]) }
    function answerRow(details) { importRowReady(JSON.stringify(details)) }
    function answerPassword(ok, message) { passwordChecked(ok, message) }
    function importFile(path, password, keyFile, placement, group, request) { record("importFile", [path, password, keyFile, placement, group, request]) }
    function exportFile(password, path, request) { record("exportFile", [password, path, request]) }
    function chooseFile(kind, title, name, request) { record("chooseFile", [kind, title, name, request]) }
    function undoPreview(id) { record("undoPreview", [id]) }
    function undoImport(id) { record("undoImport", [id]) }
    function touch() { record("touch") }

    signal settingsChanged()
    signal statusChanged()
    signal screenReady(string screen, string data)
    signal screenFailed(string screen)
    signal changePasswordDone()
    signal changePasswordWrongCurrent()
    signal websiteIconReady(string site, string icon, int quality)
    signal duplicateEntry(string editor, string path, string message)
    signal importOnboarding()
}
