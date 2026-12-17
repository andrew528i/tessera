import QtQuick

QtObject {
    id: fake
    property bool mainVisible: true
    property string mainSection: "passwords"
    property bool undoAvailable: false
    property bool sshKeys: false
    property string generatorLengths: "{\"words\":{\"from\":4,\"to\":8,\"initial\":4},\"pin\":{\"from\":4,\"to\":12,\"initial\":6}}"
    property var prefs: ({
        "shortcut": "Super+P",
        "shortcutManaged": false,
        "shortcutBackend": "portal",
        "autostart": false,
        "autostartManaged": false,
        "trayIcon": true,
        "language": "system",
        "setupDone": true,
        "backgroundNotified": true,
        "lockAfter": 1440,
        "lockOnScreenLock": true,
        "clipboardSeconds": 15,
        "generatorStyle": "strong",
        "generatorLength": 20,
        "websiteIcons": true,
        "vault": true,
        "listening": "",
        "recovery": false
    })
    property var info: ({
        "known": true,
        "vault": true,
        "unlocked": true,
        "devices": 1,
        "listening": "",
        "lastSync": 1999950000000,
        "syncError": "",
        "recovery": false,
        "syncing": false,
        "now": 2000000000000
    })
    property var calls: []
    property bool tray: true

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
    function statusJson() { return JSON.stringify(fake.info) }
    function trayAvailable() { return fake.tray }
    function searchEntries(candidates, query) {
        return JSON.stringify(JSON.parse(candidates).map((entry, index) => index).filter(index => JSON.parse(candidates)[index].title.toLowerCase().indexOf(query.toLowerCase()) >= 0))
    }
    function typedValue(name, text) { return text }
    function typedShown(name, value) { return value }
    function cardFace(number, url, tile) { return "{\"label\":\"VISA\",\"start\":\"#1a2a6c\",\"end\":\"#2f55c4\"}" }
    function qrMatrix(text) { return "00000\n01010\n00000" }
    function commit() { fake.settingsChanged(); fake.statusChanged() }
    function loadDetails(path) { record("loadDetails", [path]) }
    function loadTrash() { record("loadTrash") }
    function loadHealth() { record("loadHealth") }
    function loadActivity() { record("loadActivity") }
    function loadListen() { record("loadListen") }
    function loadDevices() { record("loadDevices") }
    function loadHistory(path) { record("loadHistory", [path]) }
    function loadGenerated() {}
    function loadCodes() {}
    function loadPhrases(text) { record("loadPhrases", [text]) }
    function applySettings() { record("applySettings") }
    function requestStatus() { record("requestStatus") }
    function openMain(section) { mainSection = section; record("openMain", [section]) }
    function closeMain() { mainVisible = false; record("closeMain") }
    function lock() { record("lock") }
    function unlock(password) { record("unlock", [password]) }
    function syncNow() { record("syncNow") }
    function quitApp() { record("quitApp") }
    function setShortcut(text) { prefs.shortcut = text; record("setShortcut", [text]); commit() }
    function configureShortcut() { record("configureShortcut") }
    function setAutostart(enabled) { prefs.autostart = enabled; record("setAutostart", [enabled]); commit() }
    function setTrayIcon(enabled) { prefs.trayIcon = enabled; record("setTrayIcon", [enabled]); commit() }
    function setLanguage(code) { prefs.language = code; record("setLanguage", [code]); commit() }
    function setLockAfter(minutes) { prefs.lockAfter = minutes; record("setLockAfter", [minutes]); commit() }
    function setLockOnScreenLock(enabled) { prefs.lockOnScreenLock = enabled; record("setLockOnScreenLock", [enabled]); commit() }
    function setClipboardSeconds(seconds) { prefs.clipboardSeconds = seconds; record("setClipboardSeconds", [seconds]); commit() }
    function setGenerator(style, length) { prefs.generatorStyle = style; prefs.generatorLength = length; record("setGenerator", [style, length]); commit() }
    function setWebsiteIcons(enabled) { prefs.websiteIcons = enabled; record("setWebsiteIcons", [enabled]); commit() }
    function dismissSetup() { prefs.setupDone = true; record("dismissSetup"); commit() }
    function setListen(enabled) { record("setListen", [enabled]) }
    function addDevice(name) { record("addDevice", [name]) }
    function renameDevice(fingerprint, name) { record("renameDevice", [fingerprint, name]) }
    function removeDevice(fingerprint) { record("removeDevice", [fingerprint]) }
    function deleteEntries(paths) { record("deleteEntries", [paths]) }
    function restoreEntries(paths) { record("restoreEntries", [paths]) }
    function purgeEntry(path) { record("purgeEntry", [path]) }
    function emptyTrash(paths) { record("emptyTrash", [paths]) }
    function moveEntries(moves, previous) { record("moveEntries", [moves, previous]) }
    function moveGroup(name, index) { record("moveGroup", [name, index]) }
    function createGroup(name) { record("createGroup", [name]) }
    function renameGroup(oldName, newName) { record("renameGroup", [oldName, newName]) }
    function deleteGroup(name) { record("deleteGroup", [name]) }
    function editEntry(path) { record("editEntry", [path]) }
    function saveEntry(request) { record("saveEntry", [request]) }
    function revertVersion(path, version) { record("revertVersion", [path, version]) }
    function changePassword(current, fresh, confirm) { record("changePassword", [current, fresh, confirm]) }
    function initVault(password, confirm, name) { record("initVault", [password, confirm, name]) }
    function joinVault(link, password, name) { record("joinVault", [link, password, name]) }
    function restoreVault(data, password, confirm, name) { record("restoreVault", [data, password, confirm, name]) }
    function undo() { record("undo") }
    function copyValue(value, message, validUntil, sensitive) { record("copyValue", [value, message]) }
    function openUrl(url) { record("openUrl", [url]) }
    function notify(message) { record("notify", [message]) }
    function markBackgroundNotified() { record("markBackgroundNotified") }
    function exportPasskey(path, password, file) { record("exportPasskey", [path]) }
    function captureEditorTotp() { record("captureEditorTotp") }
    function previewImport(path, password, keyFile) {}
    function importFile(path, password, keyFile, placement, group) {}
    function exportPreview(format, password) {}
    function exportFile(format, password, path) {}
    function undoPreview(id) {}
    function undoImport(id) {}

    signal settingsChanged()
    signal statusChanged()
    signal screenReady(string screen, string data)
}
