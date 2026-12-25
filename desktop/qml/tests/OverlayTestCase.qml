import QtQuick
import QtTest

TestCase {
    id: testCase
    when: windowShown

    readonly property var phoneTiles: ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"]
    readonly property string totpUri: "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"

    property var root: null
    property var entries: []
    property var selectedValues: []
    property var copiedValues: []
    property var copyMetadata: []
    property var openedUrls: []
    property var detailRequests: []
    property var historyRequests: []
    property var totpImports: []
    property var generatedValues: []
    property var savedEntries: []
    property var savedSnapshots: []
    property var unlockPasswords: []
    property var deletedEntries: []
    property var openInMainRequests: []
    property var passkeyExports: []
    property var passkeyNames: []
    property var passkeyRemovals: []
    property var createdGroups: []
    property var renamedGroups: []
    property var deletedGroups: []
    property var importRowRequests: []
    property var verifyRequests: []
    property var smsSelections: []
    property var generatedRequests: []
    property var generatedUses: []
    property var generatedForgets: []
    property var closeRequests: []
    property var importPreviewRequests: []
    property var importPreviewRequestIds: []
    property var importRequests: []
    property var importRequestIds: []
    property var activityRequests: []
    property var undoPreviewRequests: []
    property var undoImportRequests: []
    property var exportRequests: []

    function now() {
        return Date.now() / 1000
    }

    function initialEntries() {
        return [
            {
                "title": "GitHub",
                "url": "https://github.com",
                "username": "octocat",
                "group": "Work",
                "path": "/Work/GitHub",
                "kind": "login",
                "hasPassword": true,
                "hasTotp": true,
                "totpPeriod": 30,
                "recent": 0,
                "tags": "totp"
            },
            {
                "title": "GitLab",
                "url": "https://gitlab.com",
                "username": "developer",
                "group": "Work",
                "path": "/Work/GitLab",
                "kind": "login",
                "hasPassword": true,
                "hasTotp": false,
                "totpPeriod": 30,
                "recent": 0
            },
            {
                "title": "Mail",
                "url": "https://mail.example.com",
                "username": "person@example.com",
                "group": "Personal",
                "path": "/Personal/Mail",
                "kind": "login",
                "hasPassword": true,
                "hasTotp": false,
                "totpPeriod": 30,
                "recent": 0
            }
        ]
    }

    function record(signal, name, shape) {
        signal.connect(function() {
            testCase[name].push(shape(...arguments))
        })
    }

    function recordSave(request) {
        const copy = JSON.parse(JSON.stringify(request))
        savedSnapshots.push(copy.snapshot)
        delete copy.snapshot
        savedEntries.push(copy)
    }

    function init() {
        for (const name of ["selectedValues", "copiedValues", "copyMetadata", "openedUrls", "detailRequests", "totpImports",
                            "generatedValues", "savedEntries", "savedSnapshots", "unlockPasswords", "deletedEntries", "passkeyExports", "passkeyNames", "passkeyRemovals",
                            "createdGroups", "renamedGroups", "deletedGroups", "smsSelections", "generatedRequests",
                            "generatedUses", "generatedForgets", "closeRequests", "importPreviewRequests", "importPreviewRequestIds", "importRequests", "importRequestIds",
                            "activityRequests", "undoPreviewRequests", "undoImportRequests", "exportRequests", "openInMainRequests",
                            "importRowRequests", "verifyRequests", "historyRequests"]) {
            testCase[name] = []
        }
        const component = Qt.createComponent(Qt.resolvedUrl("../Overlay.qml"))
        verify(component.status === Component.Ready, component.errorString())
        root = component.createObject(null, { "searchEntries": searchEntries, "typedValue": (name, text) => text, "typedShown": (name, value) => value, "fieldProblem": fieldProblem, "cardFace": (number, url, tile) => ({ "label": "VISA", "start": "#1a2a6c", "end": "#2f55c4" }) })
        verify(root !== null, "cannot create Overlay.qml")
        root.generatorLengths = {
            "words": { "from": 4, "to": 8, "initial": 4 },
            "pin": { "from": 4, "to": 12, "initial": 6 },
            "letters": { "from": 8, "to": 64, "initial": 20 },
            "symbols": { "from": 8, "to": 64, "initial": 20 }
        }
        root.importSources = [
            { "id": "tessera", "origin": "file", "path": "" },
            { "id": "keepassxc", "origin": "file", "path": "" },
            { "id": "1password", "origin": "file", "path": "" },
            { "id": "bitwarden", "origin": "file", "path": "" },
            { "id": "chrome", "origin": "file", "path": "" },
            { "id": "firefox", "origin": "file", "path": "" },
            { "id": "apple", "origin": "file", "path": "" },
            { "id": "firefox-device", "origin": "device", "path": "/home/person/.mozilla/firefox/abc.default-release", "installed": true },
            { "id": "chrome-device", "origin": "device", "path": "/home/person/.config/google-chrome/Default", "installed": true }
        ]
        record(root.valueSelected, "selectedValues", (path, field, action) => [path, field, action])
        record(root.copyValueRequested, "copiedValues", (value, message) => [value, message])
        record(root.copyValueRequested, "copyMetadata", (value, message, validUntil, sensitive) => [validUntil, sensitive])
        record(root.urlOpenRequested, "openedUrls", url => url)
        record(root.passkeyExportRequested, "passkeyExports", (path, credential, password, file) => [path, credential, password, file])
        record(root.passkeyNameRequested, "passkeyNames", (path, credential, label) => [path, credential, label])
        record(root.passkeyRemoveRequested, "passkeyRemovals", (path, credential, site) => [path, credential, site])
        record(root.detailsRequested, "detailRequests", (path, hasTotp, silent) => [path, hasTotp, silent])
        record(root.totpImportRequested, "totpImports", (path, uri) => [path, uri])
        record(root.generateRequested, "generatedValues", (...values) => values)
        record(root.unlockRequested, "unlockPasswords", password => password)
        record(root.entryDeleteRequested, "deletedEntries", path => path)
        record(root.openInMainRequested, "openInMainRequests", path => path)
        record(root.groupCreateRequested, "createdGroups", path => path)
        record(root.groupRenameRequested, "renamedGroups", (oldPath, newPath) => [oldPath, newPath])
        record(root.groupDeleteRequested, "deletedGroups", (path, target) => [path, target])
        record(root.smsCodeSelected, "smsSelections", (code, action) => [code, action])
        record(root.generatedRequested, "generatedRequests", () => "list")
        record(root.freshPasswordRequested, "generatedRequests", () => "fresh")
        record(root.generatedUseRequested, "generatedUses", (...values) => values)
        record(root.generatedForgetRequested, "generatedForgets", id => id)
        record(root.closeRequested, "closeRequests", () => true)
        record(root.importPreviewRequested, "importPreviewRequests", (path, password, keyFile) => [path, password, keyFile])
        record(root.importPreviewRequested, "importPreviewRequestIds", (path, password, keyFile, request) => request)
        record(root.importRowRequested, "importRowRequests", (path, password, keyFile, key) => [path, password, keyFile, key])
        record(root.verifyRequested, "verifyRequests", password => password)
        record(root.importRequested, "importRequests", (path, password, keyFile, placement, group) => [path, password, keyFile, placement, group])
        record(root.importRequested, "importRequestIds", (path, password, keyFile, placement, group, request) => request)
        record(root.activityRequested, "activityRequests", () => true)
        record(root.undoPreviewRequested, "undoPreviewRequests", id => id)
        record(root.undoImportRequested, "undoImportRequests", id => id)
        record(root.exportRequested, "exportRequests", (password, path) => [password, path])
        record(root.historyRequested, "historyRequests", path => ["history", path])
        record(root.historyVersionRequested, "historyRequests", (path, version) => ["version", path, JSON.parse(version)])
        record(root.versionRestoreRequested, "historyRequests", (path, version, message) => ["restore", path, JSON.parse(version), message])
        root.saveEntryRequested.connect(recordSave)
        entries = initialEntries()
        root.setTargetContext("", "", "")
        root.setEntries(entries, ["Personal", "Work"])
        open("")
    }

    function cleanup() {
        root.hide()
        root.destroy()
        root = null
    }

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

    function searchEntries(candidates, query) {
        const tokens = query.toLowerCase().split(/\s+/).filter(token => token.length > 0)
        const text = candidate => [candidate.title, candidate.username, candidate.group,
            candidate.tags, candidate.urls.join(" ").replace(/[a-z][a-z0-9+.-]*:\/\//gi, "")].join(" ").toLowerCase()
        return candidates.map((candidate, index) => index)
            .filter(index => tokens.every(token => text(candidates[index]).includes(token)))
            .sort((left, right) => candidates[right].boost - candidates[left].boost
                || candidates[right].touched - candidates[left].touched
                || candidates[left].title.toLowerCase().localeCompare(candidates[right].title.toLowerCase())
                || left - right)
    }

    function open(searchText) {
        root.openOverlay(searchText)
        settle()
    }

    function answerImportRow(details) {
        root.setImportRowDetails({ "key": child("importExport").rowKey, "details": details })
    }

    function settle() {
        wait(0)
        verify(waitForPolish(root), "the layout is polished")
        tryVerify(() => root.active && root.panelHeight === Math.ceil(root.targetHeight) && child("panel").height === root.panelHeight && root.height === root.fixedHeight, 5000, "the panel settles")
        verify(waitForPolish(root), "the layout is polished")
    }

    function login(title, options = {}) {
        const value = (name, fallback) => options[name] !== undefined ? options[name] : fallback
        return {
            "originalPath": value("path", ""), "kind": "login", "group": value("group", ""), "title": title,
            "values": {
                "notes": "", "totp": value("totp", ""), "username": value("username", ""), "password": value("password", ""),
                "urls": value("url", "")
            },
            "period": value("period", 30), "digits": value("digits", 6), "algorithm": value("algorithm", "SHA1")
        }
    }

    function changed(title, options = {}, values = {}) {
        const value = (name, fallback) => options[name] !== undefined ? options[name] : fallback
        return {
            "originalPath": value("path", ""), "kind": value("kind", "login"), "group": value("group", ""), "title": title,
            "values": values,
            "period": value("period", 30), "digits": value("digits", 6), "algorithm": value("algorithm", "SHA1")
        }
    }

    function field(name, label, value, secret = false, multiline = false) {
        return { "name": name, "label": label, "value": value, "secret": secret, "multiline": multiline }
    }

    function githubFields() {
        return [
            field("username", "Username", "octocat"),
            field("password", "Password", "secret", true),
            field("website:1", "Website", "https://github.com")
        ]
    }

    function loadEditor(entry, password = "secret", totp = "") {
        const values = { "username": entry.username || "", "urls": entry.url || "", "password": password, "totp": totp, "notes": "" }
        root.setEditorValues(entry.path, values, "snapshot " + entry.path)
        wait(10)
    }

    function descendants(item) {
        const found = []
        const stack = [item]
        while (stack.length > 0) {
            const current = stack.pop()
            found.push(current)
            stack.push(...current.children)
        }
        return found
    }

    function findItem(name, inside) {
        return descendants(inside || root.contentItem).find(current => current.objectName === name) || null
    }

    function item(name) {
        const found = findItem(name)
        verify(found !== null, "no item named " + name)
        return found
    }

    function child(name) {
        const found = descendants(root.contentItem).find(current => current && current.objectName === name)
        if (found) return found
        for (const sheetName of ["importPreviewSheet", "groupDeleteSheet"]) {
            const sheet = findChild(root, sheetName)
            if (sheet) {
                const inside = descendants(sheet).find(current => current && current.objectName === name)
                if (inside) return inside
            }
        }
        return findChild(root, name)
    }

    function withChanges(base, changes) {
        return Object.assign({}, base, changes)
    }

    function kindEntries() {
        const base = { "username": "", "url": "", "group": "", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0 }
        const note = withChanges(base, { "title": "Wi-Fi", "path": "/Wi-Fi", "kind": "note", "hasTotp": true, "tags": "note,totp" })
        const card = withChanges(base, { "title": "Visa", "path": "/Visa", "kind": "card", "group": "Personal", "tags": "card" })
        return [note, card]
    }

    function detailsText(name) {
        return item("detailsValue:" + name).text
    }

    function clickAt(target, x, y) {
        settle()
        mouseClick(target, x, y)
    }

    function click(target) {
        verify(target, "nothing to click")
        clickAt(target, target.width / 2, target.height / 2)
    }

    function entryPaths() {
        const entryList = child("entryList")
        const paths = []
        for (let index = 0; index < entryList.count; ++index) {
            paths.push(entryList.itemAtIndex(index).path)
        }
        return paths
    }

    function verifyDialogInPanel(dialog) {
        const panel = child("panel")
        tryVerify(() => dialog.opened && panel.height === root.panelHeight, 3000, dialog.objectName + " opens and the panel holds it")
        const inside = (outer, x, y, width, height) => x >= outer[0] - 0.5 && y >= outer[1] - 0.5 && x + width <= outer[0] + outer[2] + 0.5 && y + height <= outer[1] + outer[3] + 0.5
        const box = [panel.x, panel.y, panel.width, panel.height]
        verify(inside(box, dialog.x, dialog.y, dialog.width, dialog.height), dialog.objectName + " lies inside the panel: " + [dialog.x, dialog.y, dialog.width, dialog.height] + " in " + box)
        let region = null
        const previous = root.setInputRegion
        root.setInputRegion = (x, y, width, height) => { region = [x, y, width, height] }
        root.updateInputRegion()
        root.setInputRegion = previous
        verify(inside(region, dialog.x, dialog.y, dialog.width, dialog.height), dialog.objectName + " can be clicked: inside the input region " + region)
        const shown = item => {
            if (!item || !item.visible) {
                return null
            }
            if (item.objectName === "dialogScrim") {
                return item
            }
            for (let index = 0; index < item.children.length; ++index) {
                const found = shown(item.children[index])
                if (found) {
                    return found
                }
            }
            return null
        }
        const scrim = shown(dialog.parent)
        verify(scrim !== null, "the dialog dims its area")
        const corner = scrim.mapToItem(panel, 0, 0)
        compare([corner.x, corner.y, scrim.width, scrim.height, scrim.radius], [0, 0, panel.width, panel.height, panel.radius], "the scrim covers exactly the rounded panel")
    }

    function verifyOuterGrid() {
        const panel = child("panel")
        compare([panel.x, panel.y], [(root.width - root.panelWidth) / 2, 0])
        compare([panel.width, panel.height], [root.panelWidth, root.panelHeight])
        compare(root.height, root.fixedHeight, "the window keeps one size, only the panel inside it changes")
        compare(root.width, root.windowWidth)
        const column = child("mainColumn")
        compare(column.x, 16)
        compare(column.y, 16)
        compare(column.width, root.panelWidth - 32)
        compare(root.panelHeight - (column.y + column.height), root.endsWithRows ? 8 : 16, "rows come as near to the bottom as to the sides, anything else keeps the margin")
    }

    function phoneTile(title) {
        const text = title.trim().toLowerCase()
        let value = 0
        for (let index = 0; index < text.length; ++index) {
            value = (Math.imul(31, value) + text.charCodeAt(index)) | 0
        }
        return phoneTiles[((value % phoneTiles.length) + phoneTiles.length) % phoneTiles.length]
    }
}
