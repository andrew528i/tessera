import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

ColumnLayout {
    id: importExport
    property bool busy: false
    property bool onboarding: false
    property bool embedded: false
    property int columnWidth: 420
    property string stage: "home"
    property string source: ""
    property string filePath: ""
    property string fileName: ""
    property var profiles: []
    property string keyFilePath: ""
    property string sourceHelpKey: ""
    property string password: ""
    property string exportPath: ""
    property string groupName: "KeePassXC"
    property string placement: "folders"
    property var sources: []
    property bool browsersExpanded: false
    property var installedSources: sources.filter(function (entry) { return entry && entry.installed === true })
    property var otherSources: sources.filter(function (entry) { return !entry || entry.installed !== true })
    property var toolSources: otherSources.filter(function (entry) { return !entry || !browserOf(entry.id) })
    property var hiddenBrowserSources: otherSources.filter(function (entry) { return entry && browserOf(entry.id) !== "" })
    property real maxHeight: 100000
    property string issueTitle: ""
    property string issueLine: ""
    property string summaryText: ""
    property string groupsText: ""
    property string healthCounts: ""
    property string previewCountsText: ""
    property var previewAlreadyRows: []
    property var previewRecycleRows: []
    property var previewConflictRows: []
    property var previewUpdateRows: []
    property var previewNewRows: []
    property bool alreadyExpanded: false
    property bool recycleExpanded: false
    property bool conflictsExpanded: true
    property bool updatesExpanded: true
    property bool newExpanded: true
    property bool rowOpen: false
    property string rowTitle: ""
    property var rowDetails: ({})
    property bool rowRevealed: false
    property bool rowAsking: false
    property bool hiddenSpace: false
    property bool rowChecking: false
    property string rowPassword: ""
    property string rowCheckError: ""
    property var issueSteps: []
    property bool issueHow: false
    property bool keyHint: false
    property var preview: ({})
    property var report: ({})
    property bool previewPending: false
    property int requestCounter: 0
    property var nextRequest: null
    property int previewCurrent: 0
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property bool exportPending: false
    property int exportCurrent: 0
    property int exportAbandoned: 0
    property bool exportThrottled: false
    property bool rowThrottled: false
    property string pendingExportPath: ""
    property bool replaceOpen: false
    property var fileExists: null
    spacing: theme.spaceM

    signal closeRequested()
    signal previewRequested(string path, string password, string keyFile, int request)
    signal rowPreviewRequested(string path, string password, string keyFile, string key)
    signal verifyRequested(string password)
    signal importRequested(string path, string password, string keyFile, string placement, string group)
    signal exportRequested(string password, string path, int request)
    signal healthRequested()
    signal notify(string message)

    TesseraPalette { id: theme }

    component IssueBlock: ColumnLayout {
        id: issueRoot
        property string prefix: "import"
        property string titleText: ""
        property string lineText: ""
        property var steps: []
        property bool expanded: false
        signal toggled()
        Layout.fillWidth: true
        spacing: theme.spaceS
        Label {
            objectName: issueRoot.prefix + "IssueTitle"
            visible: text.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: issueRoot.titleText
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            objectName: issueRoot.prefix + "Error"
            visible: text.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: issueRoot.lineText
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        OverlayButton {
            objectName: issueRoot.prefix + "How"
            visible: (issueRoot.steps || []).length > 0
            variant: "quiet"
            flush: true
            fontSize: theme.fontSmall
            Layout.alignment: Qt.AlignLeft
            text: qsTr("How?")
            onClicked: issueRoot.toggled()
        }
        Repeater {
            model: issueRoot.expanded ? (issueRoot.steps || []) : []
            Label {
                required property string modelData
                required property int index
                objectName: issueRoot.prefix + "HowStep" + (index + 1)
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: (index + 1) + ". " + modelData
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
        }
    }

    component PreviewDifference: ColumnLayout {
        id: differenceRoot
        property string prefix: "importPreview"
        property string caption: ""
        property var rows: []
        property bool open: false
        signal toggled()
        Layout.fillWidth: true
        spacing: theme.spaceXxs
        Item {
            Layout.fillWidth: true
            implicitHeight: differenceLabel.implicitHeight
            Label {
                id: differenceLabel
                objectName: differenceRoot.prefix
                text: (differenceRoot.open ? "▾ " : "▸ ") + differenceRoot.caption + " · " + differenceRoot.rows.length
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
            MouseArea {
                anchors.fill: parent
                onClicked: differenceRoot.toggled()
            }
        }
        Repeater {
            model: differenceRoot.open ? differenceRoot.rows : []
            OverlayButton {
                required property var modelData
                objectName: "importPreviewRow:" + modelData.key
                variant: "quiet"
                flush: true
                alignLeft: true
                compact: true
                Layout.fillWidth: true
                Layout.leftMargin: theme.spaceXl
                Layout.alignment: Qt.AlignLeft
                text: modelData.title
                onClicked: importExport.openRow(modelData)
            }
        }
    }

    component SourceRow: Button {
        id: sourceRow
        property var source: null
        property string sourceId: source ? source.id : ""
        property string sourceLogo: source && source.logo ? source.logo : ""
        property string sourceIconPath: source && source.icon ? source.icon : ""
        objectName: importExport.sourceObjectName(sourceId)
        Layout.fillWidth: true
        implicitHeight: 44
        padding: 0
        hoverEnabled: true
        focusPolicy: Qt.StrongFocus
        Accessible.role: Accessible.Button
        Accessible.name: text
        background: Rectangle {
            color: sourceRow.activeFocus ? theme.selection : sourceRow.hovered ? theme.midlight : "transparent"
        }
        contentItem: Item {
            implicitHeight: 44
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: theme.spaceXl
                anchors.rightMargin: theme.spaceXl
                spacing: theme.spaceL
                EntryIcon {
                    Layout.alignment: Qt.AlignVCenter
                    logo: true
                    size: 32
                    title: sourceRow.text
                    source: importExport.sourceIcon(sourceRow.sourceId, sourceRow.sourceLogo, sourceRow.sourceIconPath)
                }
                Label {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: sourceRow.text
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                    elide: Text.ElideRight
                }
            }
        }
        ToolTip.text: text
        ToolTip.delay: 500
    }

    function clearIssue() {
        issueTitle = ""
        issueLine = ""
        issueSteps = []
        issueHow = false
    }

    function showIssue(title, line, steps) {
        issueTitle = title || ""
        issueLine = line || ""
        issueSteps = steps || []
        issueHow = false
    }

    function back() {
        clearIssue()
        keyHint = false
        abandonPreview()
        if (stage === "home") {
            closeRequested()
        } else if (stage === "source" || stage === "summary" || stage === "exportCredentials") {
            if (stage === "exportCredentials") {
                abandonExport()
            }
            if (importExport.onboarding) {
                finishOnboarding()
            } else {
                reset()
            }
        } else if (stage === "profile") {
            stage = "source"
        } else if (stage === "pick") {
            stage = "source"
        } else if (stage === "credentials") {
            stage = "pick"
        } else if (stage === "preview") {
            stage = password === "" && keyFilePath === "" ? "pick" : "credentials"
        } else if (stage === "placement") {
            stage = "preview"
        }
    }

    function abandonPreview() {
        if (previewPending) {
            previewPending = false
            previewCurrent = 0
        }
    }

    function newRequest() {
        if (nextRequest) {
            return nextRequest()
        }
        requestCounter += 1
        return requestCounter
    }

    function abandonExport() {
        if (exportPending) {
            exportPending = false
            exportAbandoned = exportCurrent
            exportCurrent = 0
        }
    }

    function reset() {
        abandonPreview()
        abandonExport()
        stage = "home"
        onboarding = false
        source = ""
        filePath = ""
        fileName = ""
        profiles = []
        keyFilePath = ""
        sourceHelpKey = ""
        password = ""
        exportPath = ""
        groupName = "KeePassXC"
        placement = "folders"
        browsersExpanded = false
        preview = ({})
        report = ({})
        summaryText = ""
        groupsText = ""
        healthCounts = ""
        previewCountsText = ""
        previewAlreadyRows = []
        previewRecycleRows = []
        previewConflictRows = []
        previewUpdateRows = []
        previewNewRows = []
        alreadyExpanded = false
        recycleExpanded = false
        conflictsExpanded = true
        updatesExpanded = true
        newExpanded = true
        closeRow()
        keyHint = false
        previewCurrent = 0
        previewPending = false
        exportPending = false
        exportCurrent = 0
        exportThrottled = false
        rowThrottled = false
        pendingExportPath = ""
        replaceOpen = false
        clearIssue()
    }

    function startOnboarding() {
        reset()
        onboarding = true
        stage = "source"
    }

    function finishOnboarding() {
        onboarding = false
        reset()
        closeRequested()
    }

    function browserOf(id) {
        const base = String(id || "").replace(/-device$/, "")
        const browsers = ["chrome", "chromium", "firefox", "librewolf", "brave", "vivaldi", "edge", "opera", "samsung-internet", "duckduckgo", "vanadium"]
        return browsers.indexOf(base) >= 0 ? base : ""
    }

    function browserTitle(key) {
        switch (key) {
        case "chrome": return qsTr("Chrome")
        case "chromium": return qsTr("Chromium")
        case "firefox": return qsTr("Firefox")
        case "librewolf": return qsTr("LibreWolf")
        case "brave": return qsTr("Brave")
        case "vivaldi": return qsTr("Vivaldi")
        case "edge": return qsTr("Edge")
        case "opera": return qsTr("Opera")
        case "samsung-internet": return qsTr("Samsung Internet")
        case "duckduckgo": return qsTr("DuckDuckGo")
        case "vanadium": return qsTr("Vanadium")
        default: return key
        }
    }

    function sourceTitle(id) {
        switch (id) {
        case "keepass": case "keepassxc": return qsTr("KeePassXC")
        case "1password": case "onepassword": return qsTr("1Password")
        case "bitwarden": return qsTr("Bitwarden")
        case "apple": return qsTr("Apple Passwords")
        default:
            const base = browserOf(id)
            return base ? browserTitle(base) : qsTr("Tessera backup")
        }
    }

    function sourceLogo(id) {
        switch (id) {
        case "keepass": case "keepassxc": return "keepassxc"
        case "1password": case "onepassword": return "1password"
        case "bitwarden": return "bitwarden"
        case "apple": return "apple"
        case "tessera": return "tessera"
        default:
            const base = browserOf(id)
            return base || "tessera"
        }
    }

    function sourceIcon(id, logo, installedIcon) {
        if (installedIcon) {
            return installedIcon.startsWith("file:") ? installedIcon : "file://" + installedIcon
        }
        const key = logo || sourceLogo(id)
        return Qt.resolvedUrl("icons/source-" + key + ".svg")
    }

    function fileIcon(id) {
        const entry = (importExport.sources || []).find(function (item) { return item && item.id === id })
        return importExport.sourceIcon(id, entry && entry.logo, entry && entry.icon)
    }

    function helpKeyForId(id) {
        switch (id) {
        case "keepass": case "keepassxc": return "import_source_keepassxc_subtitle"
        case "1password": case "onepassword": return "import_source_onepassword_subtitle"
        case "bitwarden": return "import_source_bitwarden_subtitle"
        case "apple": return "import_source_apple_subtitle"
        case "tessera": return "import_source_tessera_subtitle"
        case "firefox-device": return "import_source_firefox_device_subtitle"
        case "librewolf-device": return "import_source_librewolf_device_subtitle"
        default:
            const base = browserOf(id)
            return base ? "import_source_" + base.replace("-", "_") + "_subtitle" : "import_source_tessera_subtitle"
        }
    }

    function sourceHelpText(key) {
        switch (key) {
        case "import_source_tessera_subtitle": return qsTr("Settings → Export")
        case "import_source_keepassxc_subtitle": return qsTr("KeePassXC → Export, or pick a database")
        case "import_source_onepassword_subtitle": return qsTr("1Password → File → Export")
        case "import_source_bitwarden_subtitle": return qsTr("Bitwarden → Settings → Export vault")
        case "import_source_chrome_subtitle": return qsTr("Chrome → Password Manager → Export")
        case "import_source_chromium_subtitle": return qsTr("Chromium → Password Manager → Export")
        case "import_source_firefox_subtitle": return qsTr("Firefox → Logins → Export")
        case "import_source_librewolf_subtitle": return qsTr("LibreWolf → Passwords → Export")
        case "import_source_brave_subtitle": return qsTr("Brave → Settings → Passwords → Export")
        case "import_source_vivaldi_subtitle": return qsTr("Vivaldi → Settings → Privacy → Passwords → Export")
        case "import_source_edge_subtitle": return qsTr("Edge → Settings → Passwords → Export")
        case "import_source_opera_subtitle": return qsTr("Opera → Settings → Passwords → Export")
        case "import_source_samsung_internet_subtitle": return qsTr("Samsung Internet → Settings → Privacy → Passwords → Export")
        case "import_source_duckduckgo_subtitle": return qsTr("DuckDuckGo → Settings → Passwords → Export")
        case "import_source_vanadium_subtitle": return qsTr("Vanadium → Settings → Password Manager → Export")
        case "import_source_apple_subtitle": return qsTr("On iPhone: Settings → Apps → Safari → Export")
        case "import_source_firefox_device_subtitle": return qsTr("Reads saved logins from Firefox on this computer")
        case "import_source_librewolf_device_subtitle": return qsTr("Reads saved logins from LibreWolf on this computer")
        default: return ""
        }
    }

    function sourceObjectName(id) {
        switch (id) {
        case "keepassxc": return "importSourceKeepass"
        case "1password": case "onepassword": return "importSourceOnepassword"
        case "bitwarden": return "importSourceBitwarden"
        case "apple": return "importSourceApple"
        default: {
            const camel = String(id || "tessera").split("-").map(function (word) {
                return word.charAt(0).toUpperCase() + word.slice(1)
            }).join("")
            return "importSource" + camel
        }
        }
    }

    function pickLabel(kind) {
        switch (kind) {
        case "keepass": return qsTr("Pick a KeePassXC export or database")
        case "1password": case "onepassword": return qsTr("Pick a 1Password export")
        case "bitwarden": return qsTr("Pick a Bitwarden export")
        case "apple": return qsTr("Pick an Apple Passwords export")
        case "firefox-device": return browserTitle(browserOf(kind))
        case "librewolf-device": return browserTitle(browserOf(kind))
        default:
            if (browserOf(kind)) return qsTr("Pick a %1 export").arg(browserTitle(browserOf(kind)))
            return qsTr("Pick a Tessera backup file")
        }
    }

    function groupFor(id) {
        switch (id) {
        case "keepass": case "keepassxc": return "KeePassXC"
        case "1password": case "onepassword": return "1Password"
        case "bitwarden": return "Bitwarden"
        case "apple": return "Apple Passwords"
        case "chrome": case "chrome-device": return "Chrome"
        case "firefox": case "firefox-device": return "Firefox"
        default:
            const base = browserOf(id)
            return base ? browserTitle(base) : ""
        }
    }

    function passwordlessSource() {
        return !["keepass", "keepassxc", "1password", "onepassword", "bitwarden", "tessera"].includes(source)
    }

    function localPath(url) {
        const text = url.toString()
        return decodeURIComponent(text.replace(/^file:\/\//, ""))
    }

    function baseName(path) {
        const parts = path.split("/")
        return parts[parts.length - 1]
    }

    function folderName(path) {
        const index = path.lastIndexOf("/")
        return index > 0 ? path.slice(0, index) : "/"
    }

    function restrictedSteps() {
        return [
            qsTr("Open Bitwarden → Tools → Export vault"),
            qsTr("Choose File format: JSON and “Password protected”"),
            qsTr("Enter a file password and export")
        ]
    }

    function openFailed(message, kind, request) {
        if (request !== undefined && request >= 0 && request !== previewCurrent) {
            return
        }
        previewCurrent = 0
        previewPending = false
        if (kind === "busy") {
            showIssue("", message, [])
            return
        }
        if (kind === "restricted") {
            showIssue(qsTr("This file opens only in Bitwarden"), qsTr("Export again and choose “Password protected” JSON"), restrictedSteps())
            keyHint = false
            stage = "pick"
            return
        }
        if (kind === "unsupported") {
            showIssue(qsTr("This file is not supported"), qsTr("Choose a file exported from one of the apps above"), [])
            keyHint = false
            stage = "pick"
            return
        }
        if (kind === "damaged") {
            showIssue(qsTr("This file is damaged"), qsTr("It could not be read. Export it again from the app that made it."), [])
            keyHint = false
            stage = "pick"
            return
        }
        if (kind === "empty") {
            showIssue(qsTr("Nothing to import"), qsTr("This file has no entries. Export it again from the app that made it."), [])
            keyHint = false
            stage = "pick"
            return
        }
        if (kind === "wrong-password") {
            if (password.length === 0) {
                showIssue("", qsTr("Enter the password this file was made with."), [])
                keyHint = source === "keepass"
                stage = "credentials"
                return
            }
            if (source === "keepass" && keyFilePath === "") {
                showIssue("", qsTr("Wrong password, or this file also needs a key file"), [])
                keyHint = true
            } else {
                showIssue(qsTr("Wrong password"), qsTr("Enter the password this file was made with."), [])
                keyHint = source === "keepass"
            }
            stage = "credentials"
            return
        }
        if (kind === "unreadable") {
            showIssue(qsTr("This file cannot be read"), qsTr("Check that you can open it, or choose another file."), [])
            keyHint = false
            stage = "pick"
            return
        }
        if (kind === "too-large") {
            showIssue(qsTr("This file is too large"), qsTr("Files can be up to 24 MB."), [])
            keyHint = false
            if (stage !== "credentials") stage = "pick"
            return
        }
        if (source === "keepass" && keyFilePath === "") {
            showIssue("", qsTr("Wrong password, or this file also needs a key file"), [])
            keyHint = true
            stage = "credentials"
            return
        }
        if (stage === "credentials") {
            showIssue(qsTr("Could not open this file"), message || qsTr("Enter the password this file was made with."), [])
            keyHint = false
        } else {
            showIssue(qsTr("Could not open this file"), message || qsTr("It could not be read. Export it again from the app that made it."), [])
            keyHint = false
            stage = "pick"
        }
    }

    function startImport(kind, helpKey) {
        abandonPreview()
        source = kind === "keepassxc" ? "keepass" : kind === "1password" ? "onepassword" : kind
        filePath = ""
        fileName = ""
        profiles = []
        keyFilePath = ""
        sourceHelpKey = helpKey || helpKeyForId(source)
        password = ""
        preview = ({})
        report = ({})
        clearIssue()
        keyHint = false
        groupName = groupFor(kind)
        placement = "folders"
        stage = "pick"
    }

    function pickSource(item) {
        abandonPreview()
        if ((item.id === "firefox-device" || item.id === "librewolf-device") && item.path) {
            source = item.id
            filePath = item.path
            fileName = ""
            profiles = item.profiles || []
            keyFilePath = ""
            sourceHelpKey = item.helpKey || helpKeyForId(item.id)
            password = ""
            preview = ({})
            report = ({})
            clearIssue()
            keyHint = false
            placement = "folders"
            groupName = groupFor(item.id)
            if (profiles.length > 1) {
                stage = "profile"
                return
            }
            stage = "pick"
            requestPreview()
            return
        }
        startImport(item.id, item.helpKey)
    }

    function chooseProfile(profile) {
        if (!profile || !profile.path) {
            return
        }
        filePath = profile.path
        fileName = ""
        stage = "pick"
        requestPreview()
    }

    function pickFile(path) {
        filePath = path
        fileName = baseName(path)
        keyFilePath = ""
        password = ""
        keyHint = source === "keepass"
        clearIssue()
        stage = source === "tessera" ? "credentials" : "pick"
        if (source !== "tessera") requestPreview()
    }

    function pickKeyFile(path) {
        keyFilePath = path
        keyHint = false
        clearIssue()
    }

    function removeKeyFile() {
        keyFilePath = ""
        keyHint = source === "keepass"
        clearIssue()
    }

    function requestPreview() {
        if (busy || !filePath) return
        clearIssue()
        keyHint = false
        previewPending = true
        previewCurrent = newRequest()
        previewRequested(filePath, password, keyFilePath, previewCurrent)
    }

    function previewCounts(value) {
        const data = value || {}
        const parts = []
        const logins = Math.max(0, (data.logins || 0) - (data.passkeys || 0))
        if (logins > 0) parts.push(logins === 1 ? qsTr("1 login") : qsTr("%1 logins").arg(logins))
        if ((data.notes || 0) > 0) parts.push(data.notes === 1 ? qsTr("1 note") : qsTr("%1 notes").arg(data.notes))
        if ((data.cards || 0) > 0) parts.push(data.cards === 1 ? qsTr("1 card") : qsTr("%1 cards").arg(data.cards))
        if ((data.ssh || 0) > 0) parts.push(data.ssh === 1 ? qsTr("1 SSH key") : qsTr("%1 SSH keys").arg(data.ssh))
        if ((data.passkeys || 0) > 0) parts.push(data.passkeys === 1 ? qsTr("1 passkey") : qsTr("%1 passkeys").arg(data.passkeys))
        return parts.join(" · ")
    }

    function setPreview(value, request) {
        if (request !== undefined && request >= 0 && request !== previewCurrent) {
            return
        }
        previewCurrent = 0
        previewPending = false
        if (!value || !(value.total > 0 || (value.skipped || []).length > 0)) {
            showIssue(qsTr("Nothing to import"), qsTr("This file has no entries. Export it again from the app that made it."), [])
            preview = ({})
            previewCountsText = ""
            previewAlreadyRows = []
            previewRecycleRows = []
            previewConflictRows = []
            previewUpdateRows = []
            previewNewRows = []
            closeRow()
            keyHint = false
            stage = "pick"
            return
        }
        clearIssue()
        preview = value
        const rows = value.rows || []
        previewCountsText = previewCounts(value)
        previewConflictRows = rows.filter(row => !row.in_recycle_bin && row.status && row.status.kind === "conflict")
        previewUpdateRows = rows.filter(row => !row.in_recycle_bin && row.status && row.status.kind === "update")
        previewNewRows = rows.filter(row => !row.in_recycle_bin && (!row.status || row.status.kind === "new"))
        previewAlreadyRows = rows.filter(row => !row.in_recycle_bin && row.status && row.status.kind === "copy")
        previewRecycleRows = rows.filter(row => row.in_recycle_bin)
        conflictsExpanded = true
        updatesExpanded = true
        newExpanded = true
        alreadyExpanded = false
        recycleExpanded = false
        closeRow()
        stage = "preview"
    }

    function fieldLabel(name) {
        switch (name) {
        case "title": return qsTr("Title")
        case "username": return qsTr("Username")
        case "password": return qsTr("Password")
        case "urls": case "url": return qsTr("Websites")
        case "totp": return qsTr("One-time code")
        case "notes": return qsTr("Notes")
        case "card.holder": return qsTr("Card holder")
        case "card.number": return qsTr("Card number")
        case "card.expiry": return qsTr("Expiry")
        case "card.cvv": return qsTr("CVV")
        case "card.pin": return qsTr("PIN")
        case "ssh.public": return qsTr("Public key")
        case "ssh.private": return qsTr("Private key")
        case "ssh.passphrase": return qsTr("Passphrase")
        default:
            if (String(name).indexOf("custom.") === 0) return String(name).slice(7)
            return name
        }
    }

    function findField(fields, name) {
        return (fields || []).find(function (field) { return field.name === name }) || null
    }

    function fieldText(field) {
        if (!field) return "—"
        if (field.protected && !importExport.rowRevealed) return field.masked || field.value
        return field.shown || field.value
    }

    function hasProtected(details) {
        const fields = details.fields || []
        if (fields.some(field => field.protected)) return true
        if (details.existing && (details.existing.fields || []).some(field => field.protected)) return true
        return (details.history || []).some(version => (version.fields || []).some(field => field.protected))
    }

    function previewNames(details) {
        const names = []
        for (const field of details.fields || []) {
            if (names.indexOf(field.name) < 0) names.push(field.name)
        }
        for (const field of (details.existing ? details.existing.fields : []) || []) {
            if (names.indexOf(field.name) < 0) names.push(field.name)
        }
        return names
    }

    function statusText(details) {
        const status = details.status || {}
        if (status.kind === "copy") return qsTr("Already in Tessera")
        if (status.kind === "conflict") return qsTr("Conflicts with “%1”").arg(details.existing ? details.existing.title : "")
        if (status.kind === "update") return qsTr("Updates “%1”").arg(details.existing ? details.existing.title : "")
        return qsTr("New entry")
    }

    function versionTime(at) {
        return Qt.formatDateTime(new Date(at), Qt.DefaultLocaleShortDate)
    }

    function openRow(row) {
        rowTitle = row && row.title ? row.title : ""
        rowDetails = ({})
        rowRevealed = false
        rowAsking = false
        rowChecking = false
        rowPassword = ""
        rowCheckError = ""
        rowOpen = true
        rowPreviewRequested(filePath, password, keyFilePath, row ? row.key : "")
    }

    function setRowDetails(details) {
        if (!rowOpen) return
        rowDetails = details || ({})
    }

    function setPasswordChecked(ok, message) {
        if (!rowAsking) return
        rowChecking = false
        if (ok) {
            rowRevealed = true
            rowAsking = false
            rowCheckError = ""
            rowThrottled = false
            rowPassword = ""
        } else {
            rowCheckError = message || qsTr("Wrong password")
            if (throttleSeconds > 0) {
                rowThrottled = true
                rowCheckError = throttleMessage || rowCheckError
            }
        }
    }

    function askCheck() {
        if (rowRevealed) {
            rowRevealed = false
            return
        }
        rowAsking = true
        rowChecking = false
        rowPassword = ""
        rowCheckError = ""
        rowThrottled = false
    }

    function submitCheck() {
        if (rowPassword.length === 0 || rowChecking || throttleSeconds > 0) return
        rowChecking = true
        rowCheckError = ""
        verifyRequested(rowPassword)
    }

    function closeRow() {
        rowOpen = false
        rowTitle = ""
        rowDetails = ({})
        rowRevealed = false
        rowAsking = false
        rowChecking = false
        rowPassword = ""
        rowCheckError = ""
        rowThrottled = false
    }

    function continueToPlacement() {
        if (importExport.onboarding) {
            importExport.requestImport()
        } else {
            stage = "placement"
        }
    }

    function requestImport() {
        if (!busy && filePath) {
            importRequested(filePath, password, keyFilePath, placement, groupName.trim() || "KeePassXC")
        }
    }

    function setReport(value) {
        report = value
        password = ""
        keyFilePath = ""
        keyHint = false
        clearIssue()
        summaryText = reportLine()
        groupsText = groupsLine()
        healthCounts = healthText()
        stage = "summary"
    }

    function reportLine() {
        const total = (report.added || 0) + (report.replaced || 0) + (report.copied || 0) + (report.updated || 0)
        if (total === 0) return qsTr("The file holds nothing new")
        return total === 1 ? qsTr("1 entry imported") : qsTr("%1 entries imported").arg(total)
    }

    function groupsLine() {
        const groups = report.groups || 0
        if (groups <= 0) return ""
        return groups === 1 ? qsTr("1 group") : qsTr("%1 groups").arg(groups)
    }

    function healthText() {
        const weak = report.weak || 0
        const reused = report.reused || 0
        const parts = []
        if (weak > 0) parts.push(weak === 1 ? qsTr("1 weak password") : qsTr("%1 weak passwords").arg(weak))
        if (reused > 0) parts.push(reused === 1 ? qsTr("1 reused password") : qsTr("%1 reused passwords").arg(reused))
        return parts.join(" · ")
    }

    function startExport() {
        password = ""
        exportPath = ""
        exportPending = false
        exportCurrent = 0
        exportThrottled = false
        pendingExportPath = ""
        clearIssue()
        stage = "exportCredentials"
    }

    function openFile(path) {
        reset()
        source = "tessera"
        filePath = path
        fileName = baseName(path)
        keyHint = false
        stage = /\.tessera$/i.test(path) ? "credentials" : "pick"
        if (stage !== "credentials") requestPreview()
    }

    function skipReasonText(reason) {
        return reason === "recycle-bin" ? qsTr("in the KeePassXC recycle bin") : reason === "passkey" ? qsTr("the passkey key could not be converted") : reason === "too-large" ? qsTr("too large") : reason === "ssh" ? qsTr("SSH keys are not supported in this version") : reason
    }

    function warningReasonText(kind) {
        return kind === "expired" ? qsTr("expired") : kind === "totp" ? qsTr("One-time code kept as a custom field") : kind === "lost-tags" ? qsTr("Tags are not imported") : kind === "lost-history" ? qsTr("Earlier versions are not imported") : kind === "lost-attachments" ? qsTr("Attachments are not imported") : kind === "lost-icons" ? qsTr("The icon is not imported") : kind === "lost-favorites" ? qsTr("Favourites are not imported") : kind === "lost-passkeys" ? qsTr("Only one passkey of this entry is imported") : kind === "too-large" ? qsTr("too large") : kind
    }

    function importNotices() {
        const items = []
        const seen = {}
        const add = (title, reason) => {
            const key = (title || "") + "\u0000" + reason
            if (seen[key]) {
                return
            }
            seen[key] = true
            items.push({ "title": title || "", "reason": reason })
        }
        for (const item of preview.skipped || []) {
            add(item.title, skipReasonText(item.reason))
        }
        for (const item of preview.warnings || []) {
            add(item.title, warningReasonText(item.kind))
        }
        return items
    }

    function exportDefaultName() {
        const now = new Date()
        const pad = value => String(value).padStart(2, "0")
        return "tessera-" + now.getFullYear() + "-" + pad(now.getMonth() + 1) + "-" + pad(now.getDate()) + ".tessera"
    }

    function tesseraPath(path) {
        return /\.tessera$/i.test(path) ? path : path + ".tessera"
    }

    function prepareExportDialog() {
        const folder = String(exportSaveDialog.currentFolder).replace(/\/+$/, "")
        exportSaveDialog.selectedFile = folder + "/" + exportDefaultName()
    }

    function openExportDialog() {
        if (exportPath === "" && password.length > 0) {
            prepareExportDialog()
            exportSaveDialog.open()
        }
    }

    function chooseExportFile(path) {
        if (!busy && exportPath === "" && password.length > 0) {
            const target = tesseraPath(path)
            const exists = importExport.fileExists ? importExport.fileExists(target) : false
            if (exists) {
                pendingExportPath = target
                replaceOpen = true
                return
            }
            sendExport(target)
        }
    }

    function sendExport(target) {
        exportPath = target
        exportPending = true
        exportCurrent = newRequest()
        exportThrottled = false
        exportRequested(password, target, exportCurrent)
    }

    function exportAnswer(request) {
        const unnamed = request === undefined || request < 0
        if (exportPending && (unnamed || request === exportCurrent)) {
            return "current"
        }
        if (exportAbandoned !== 0 && (unnamed || request === exportAbandoned)) {
            exportAbandoned = 0
            return "abandoned"
        }
        return unnamed ? "current" : ""
    }

    function confirmReplaceExport() {
        if (pendingExportPath === "") {
            return
        }
        const target = pendingExportPath
        pendingExportPath = ""
        replaceOpen = false
        sendExport(target)
    }

    function cancelReplaceExport() {
        pendingExportPath = ""
        replaceOpen = false
    }

    function finishExport(message, request) {
        const answer = exportAnswer(request)
        if (answer === "") {
            return
        }
        if (answer === "current") {
            exportPending = false
            exportCurrent = 0
            reset()
        }
        if (message) {
            notify(message)
        }
    }

    function exportFailureLine(message, kind) {
        if (kind === "wrong-password") return qsTr("Wrong password")
        if (kind === "throttled") return message
        return message || qsTr("Could not export the file")
    }

    function exportFailed(message, kind, request) {
        const answer = exportAnswer(request)
        if (answer === "abandoned") {
            notify(exportFailureLine(message, kind))
            return
        }
        if (answer === "") {
            return
        }
        exportPending = false
        exportCurrent = 0
        exportPath = ""
        exportThrottled = kind === "throttled"
        if (kind === "busy") {
            showIssue("", message, [])
        } else if (kind === "wrong-password") {
            showIssue(qsTr("Wrong password"), qsTr("Enter your master password and try again."), [])
        } else if (kind === "throttled") {
            showIssue("", message, [])
        } else {
            showIssue(qsTr("Could not export the file"), message || qsTr("Check that you can write to the folder and that it has free space."), [])
        }
        stage = "exportCredentials"
    }

    onThrottleSecondsChanged: {
        if (throttleSeconds === 0) {
            if (exportThrottled) {
                exportThrottled = false
                clearIssue()
            }
            if (rowThrottled) {
                rowThrottled = false
                rowCheckError = ""
            }
        }
    }

    focus: true

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceM
        OverlayButton {
            objectName: "importExportBack"
            visible: !importExport.embedded || importExport.onboarding
            iconName: "back"
            Layout.preferredWidth: 40
            enabled: !importExport.busy
            onClicked: importExport.back()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
            Accessible.name: qsTr("Back")
        }
        Label {
            objectName: "importExportTitle"
            text: importExport.stage === "home"
                ? qsTr("Import and export")
                : importExport.stage === "exportCredentials"
                    ? qsTranslate("ImportTitle", "Export")
                    : qsTranslate("ImportTitle", "Import")
            color: theme.windowText
            font.pixelSize: theme.fontLarge
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
    }

    ColumnLayout {
        visible: importExport.stage === "home"
        Layout.fillWidth: true
        spacing: theme.spaceM
        OverlayButton {
            objectName: "importButton"
            Layout.alignment: Qt.AlignLeft
            text: qsTr("Import from a file…")
            enabled: !importExport.busy
            onClicked: importExport.stage = "source"
        }
        OverlayButton {
            objectName: "exportTesseraButton"
            Layout.alignment: Qt.AlignLeft
            text: qsTr("Export…")
            enabled: !importExport.busy
            onClicked: importExport.startExport()
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Encrypted with your master password. Everything in the vault is kept, including attachments and earlier versions.")
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
    }

    ColumnLayout {
        visible: importExport.stage === "source"
        Layout.fillWidth: true
        spacing: theme.spaceM
        Label {
            text: qsTr("Where do your passwords come from?")
            color: theme.windowText
            font.pixelSize: theme.fontBody
        }
        ScrollView {
            id: sourceScroll
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(sourcePanel.implicitHeight, Math.max(64, importExport.maxHeight - 56))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical: TesseraScrollBar {
                parent: sourceScroll
                x: sourceScroll.mirrored ? 0 : sourceScroll.width - width
                y: sourceScroll.topPadding
                height: sourceScroll.availableHeight
            }
            ColumnLayout {
                width: sourceScroll.availableWidth
                spacing: 0
                Rectangle {
                    id: sourcePanel
                    Layout.fillWidth: true
                    Layout.maximumWidth: 600
                    Layout.alignment: Qt.AlignLeft
                    implicitHeight: panelColumn.implicitHeight
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true
                    ColumnLayout {
                        id: panelColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        spacing: 0
                        Label {
                            visible: importExport.installedSources.length > 0
                            Layout.leftMargin: theme.spaceXl
                            Layout.topMargin: theme.spaceM
                            Layout.bottomMargin: theme.spaceXs
                            text: qsTr("Installed on this computer")
                            color: theme.placeholderText
                            font.pixelSize: theme.fontCaption
                        }
                        Repeater {
                            model: importExport.installedSources
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle {
                                    visible: index > 0
                                    Layout.fillWidth: true
                                    Layout.leftMargin: theme.spaceXl
                                    Layout.rightMargin: theme.spaceXl
                                    height: 1
                                    color: theme.mid
                                }
                                SourceRow {
                                    source: modelData
                                    text: importExport.sourceTitle(modelData.id)
                                    enabled: !importExport.busy
                                    onClicked: importExport.pickSource(modelData)
                                }
                            }
                        }
                        Label {
                            visible: importExport.installedSources.length > 0
                            Layout.leftMargin: theme.spaceXl
                            Layout.topMargin: theme.spaceM
                            Layout.bottomMargin: theme.spaceXs
                            text: qsTr("Other")
                            color: theme.placeholderText
                            font.pixelSize: theme.fontCaption
                        }
                        Repeater {
                            model: importExport.toolSources
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle {
                                    visible: index > 0
                                    Layout.fillWidth: true
                                    Layout.leftMargin: theme.spaceXl
                                    Layout.rightMargin: theme.spaceXl
                                    height: 1
                                    color: theme.mid
                                }
                                SourceRow {
                                    source: modelData
                                    text: importExport.sourceTitle(modelData.id)
                                    enabled: !importExport.busy
                                    onClicked: importExport.pickSource(modelData)
                                }
                            }
                        }
                        ColumnLayout {
                            visible: importExport.hiddenBrowserSources.length > 0
                            Layout.fillWidth: true
                            spacing: 0
                            Rectangle {
                                visible: importExport.toolSources.length > 0
                                Layout.fillWidth: true
                                Layout.leftMargin: theme.spaceXl
                                Layout.rightMargin: theme.spaceXl
                                height: 1
                                color: theme.mid
                            }
                            Button {
                                id: otherBrowsersButton
                                objectName: "importOtherBrowsers"
                                Layout.fillWidth: true
                                implicitHeight: 44
                                padding: 0
                                hoverEnabled: true
                                focusPolicy: Qt.StrongFocus
                                Accessible.role: Accessible.Button
                                Accessible.name: qsTr("Other browsers")
                                text: qsTr("Other browsers")
                                background: Rectangle {
                                    color: otherBrowsersButton.activeFocus ? theme.selection : otherBrowsersButton.hovered ? theme.midlight : "transparent"
                                }
                                contentItem: Item {
                                    implicitHeight: 44
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: theme.spaceXl
                                        anchors.rightMargin: theme.spaceXl
                                        spacing: theme.spaceL
                                        EntryIcon {
                                            Layout.alignment: Qt.AlignVCenter
                                            logo: true
                                            size: 32
                                            title: otherBrowsersButton.text
                                            source: Qt.resolvedUrl("icons/source-browser.svg")
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            Layout.alignment: Qt.AlignVCenter
                                            text: otherBrowsersButton.text
                                            color: theme.windowText
                                            font.pixelSize: theme.fontBody
                                        }
                                        Label {
                                            Layout.alignment: Qt.AlignVCenter
                                            text: "›"
                                            color: theme.placeholderText
                                            font.pixelSize: theme.fontTitle
                                            rotation: importExport.browsersExpanded ? 90 : 0
                                        }
                                    }
                                }
                                onClicked: importExport.browsersExpanded = !importExport.browsersExpanded
                                ToolTip.text: qsTr("Other browsers")
                                ToolTip.delay: 500
                            }
                        }
                        Repeater {
                            model: importExport.hiddenBrowserSources
                            ColumnLayout {
                                visible: importExport.browsersExpanded
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: theme.spaceXl
                                    Layout.rightMargin: theme.spaceXl
                                    height: 1
                                    color: theme.mid
                                }
                                SourceRow {
                                    source: modelData
                                    text: importExport.sourceTitle(modelData.id)
                                    enabled: !importExport.busy
                                    onClicked: importExport.pickSource(modelData)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "profile"
        Layout.fillWidth: true
        spacing: theme.spaceM
        Label {
            text: importExport.sourceTitle(importExport.source)
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Choose a profile")
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        ScrollView {
            id: profileScroll
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(profileButtons.implicitHeight, Math.max(64, importExport.maxHeight - 168))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical: TesseraScrollBar {
                parent: profileScroll
                x: profileScroll.mirrored ? 0 : profileScroll.width - width
                y: profileScroll.topPadding
                height: profileScroll.availableHeight
            }
            ColumnLayout {
                id: profileButtons
                width: parent.width
                spacing: theme.spaceM
                Repeater {
                    model: importExport.profiles
                    OverlayButton {
                        objectName: "importProfile_" + index
                        Layout.fillWidth: true
                        text: modelData.name
                        enabled: !importExport.busy
                        onClicked: importExport.chooseProfile(modelData)
                    }
                }
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "pick"
        Layout.fillWidth: true
        spacing: theme.spaceM
        IssueBlock {
            prefix: "importPick"
            visible: importExport.issueTitle.length > 0 || importExport.issueLine.length > 0
            titleText: importExport.issueTitle
            lineText: importExport.issueLine
            steps: importExport.issueSteps
            expanded: importExport.issueHow
            onToggled: importExport.issueHow = !importExport.issueHow
        }
        OverlayButton {
            objectName: "importChooseAnother"
            visible: importExport.issueTitle.length > 0 || importExport.issueLine.length > 0
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Choose another file")
            enabled: !importExport.busy
            onClicked: importFileDialog.open()
        }
        Label {
            objectName: "importPickLabel"
            visible: importExport.issueTitle.length === 0 && importExport.issueLine.length === 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: importExport.pickLabel(importExport.source)
            color: theme.windowText
            font.pixelSize: theme.fontBody
        }
        Label {
            objectName: "importSourceHint"
            visible: importExport.issueTitle.length === 0 && importExport.issueLine.length === 0 && importExport.sourceHelpText(importExport.sourceHelpKey).length > 0 && importExport.browserOf(importExport.source) !== ""
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: importExport.sourceHelpText(importExport.sourceHelpKey)
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        Label {
            objectName: "importDeviceHint"
            visible: importExport.issueTitle.length === 0 && importExport.issueLine.length === 0 && importExport.source.endsWith("-device") && !["firefox-device", "librewolf-device"].includes(importExport.source)
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("%1 keeps your passwords locked on this computer. Export them to a file in %1, then choose it here.").arg(importExport.sourceTitle(importExport.source))
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        RowLayout {
            visible: importExport.fileName !== "" && importExport.issueTitle.length === 0 && importExport.issueLine.length === 0
            spacing: theme.spaceL
            Image {
                source: importExport.fileIcon(importExport.source)
                sourceSize.width: 26
                sourceSize.height: 26
                Layout.preferredWidth: 26
                Layout.preferredHeight: 26
                fillMode: Image.PreserveAspectFit
                smooth: true
            }
            Label {
                objectName: "importPickedFile"
                Layout.fillWidth: true
                elide: Text.ElideMiddle
                text: importExport.fileName
                color: theme.windowText
                font.pixelSize: theme.fontBody
                font.weight: Font.DemiBold
            }
        }
        OverlayButton {
            objectName: "chooseImportFile"
            visible: importExport.issueTitle.length === 0 && importExport.issueLine.length === 0
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: importExport.fileName ? qsTr("Choose another file") : qsTr("Choose file…")
            enabled: !importExport.busy
            onClicked: importFileDialog.open()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "credentials"
        Layout.fillWidth: true
        spacing: theme.spaceM
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceL
            Image {
                objectName: "importFileNameIcon"
                source: importExport.fileIcon(importExport.source)
                sourceSize.width: 26
                sourceSize.height: 26
                Layout.preferredWidth: 26
                Layout.preferredHeight: 26
                fillMode: Image.PreserveAspectFit
                smooth: true
            }
            Label {
                objectName: "importFileName"
                Layout.fillWidth: true
                elide: Text.ElideMiddle
                text: importExport.fileName
                color: theme.windowText
                font.pixelSize: theme.fontBody
                font.weight: Font.DemiBold
            }
        }
        Label {
            objectName: "importPasswordLabel"
            text: qsTr("Password for the file")
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: importPassword.activeFocus ? theme.highlight : theme.mid
            TextInput {
                id: importPassword
                objectName: "importPassword"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: theme.spaceL
                anchors.rightMargin: theme.spaceL
                anchors.verticalCenter: parent.verticalCenter
                color: theme.windowText
                selectionColor: theme.highlight
                selectedTextColor: theme.highlightedText
                font.pixelSize: theme.fontBody
                echoMode: TextInput.Password
                text: importExport.password
                onTextChanged: importExport.password = text
                onAccepted: importExport.requestPreview()
            }
        }
        IssueBlock {
            visible: importExport.issueTitle.length > 0 || importExport.issueLine.length > 0
            titleText: importExport.issueTitle
            lineText: importExport.issueLine
            steps: importExport.issueSteps
            expanded: importExport.issueHow
            onToggled: importExport.issueHow = !importExport.issueHow
        }
        RowLayout {
            visible: importExport.source === "keepass" && importExport.keyFilePath !== ""
            Layout.fillWidth: true
            spacing: theme.spaceL
            Label {
                objectName: "importKeyFileName"
                Layout.fillWidth: true
                elide: Text.ElideMiddle
                text: qsTr("Key file: %1").arg(importExport.baseName(importExport.keyFilePath))
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            OverlayButton {
                objectName: "removeImportKeyFile"
                variant: "quiet"
                flush: true
                fontSize: theme.fontSmall
                text: qsTr("Remove")
                enabled: !importExport.busy
                onClicked: importExport.removeKeyFile()
            }
        }
        OverlayButton {
            visible: importExport.source === "keepass" && importExport.keyFilePath === "" && importExport.keyHint
            objectName: "chooseImportKeyFile"
            variant: "quiet"
            flush: true
            fontSize: theme.fontSmall
            Layout.alignment: Qt.AlignLeft
            text: qsTr("Choose key file")
            enabled: !importExport.busy
            onClicked: importKeyDialog.open()
        }
        OverlayButton {
            objectName: "importPreviewButton"
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: importExport.onboarding ? qsTr("Continue") : qsTr("Preview")
            enabled: !importExport.busy && importExport.filePath !== ""
            onClicked: importExport.requestPreview()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "preview" && !importExport.busy
        Layout.fillWidth: true
        spacing: theme.spaceS
        Label {
            text: qsTr("Check what will be imported")
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "importPreviewCounts"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: theme.windowText
            font.pixelSize: theme.fontSmall
            text: importExport.previewCountsText.length > 0 ? importExport.previewCountsText : (importExport.preview.total > 0 ? qsTr("The file holds nothing to import") : qsTr("Nothing here can be imported"))
        }
        PreviewDifference {
            prefix: "importPreviewConflicts"
            caption: qsTr("Conflicts")
            rows: importExport.previewConflictRows
            open: importExport.conflictsExpanded
            visible: importExport.previewConflictRows.length > 0
            onToggled: importExport.conflictsExpanded = !importExport.conflictsExpanded
        }
        PreviewDifference {
            prefix: "importPreviewUpdates"
            caption: qsTr("Updates")
            rows: importExport.previewUpdateRows
            open: importExport.updatesExpanded
            visible: importExport.previewUpdateRows.length > 0
            onToggled: importExport.updatesExpanded = !importExport.updatesExpanded
        }
        PreviewDifference {
            prefix: "importPreviewNew"
            caption: qsTr("New entries")
            rows: importExport.previewNewRows
            open: importExport.newExpanded
            visible: importExport.previewNewRows.length > 0
            onToggled: importExport.newExpanded = !importExport.newExpanded
        }
        PreviewDifference {
            prefix: "importPreviewAlready"
            caption: qsTr("Already in Tessera")
            rows: importExport.previewAlreadyRows
            open: importExport.alreadyExpanded
            visible: importExport.previewAlreadyRows.length > 0
            onToggled: importExport.alreadyExpanded = !importExport.alreadyExpanded
        }
        PreviewDifference {
            prefix: "importPreviewRecycle"
            caption: qsTr("From the recycle bin")
            rows: importExport.previewRecycleRows
            open: importExport.recycleExpanded
            visible: importExport.previewRecycleRows.length > 0
            onToggled: importExport.recycleExpanded = !importExport.recycleExpanded
        }
        Repeater {
            model: importExport.importNotices()
            Label {
                objectName: "importPreviewNotice"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
                text: qsTr("“%1”: %2").arg(modelData.title).arg(modelData.reason)
            }
        }
        OverlayButton {
            objectName: "importNextButton"
            visible: importExport.preview.total > 0
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Continue")
            enabled: !importExport.busy
            onClicked: importExport.continueToPlacement()
        }
        RowLayout {
            visible: !(importExport.preview.total > 0)
            Layout.fillWidth: true
            spacing: theme.spaceM
            OverlayButton {
                objectName: "importPreviewNothingBack"
                text: qsTr("Back")
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                onClicked: importExport.back()
            }
            OverlayButton {
                objectName: "importPreviewNothingChoose"
                text: qsTr("Choose another file")
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                onClicked: importFileDialog.open()
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "placement"
        Layout.fillWidth: true
        spacing: theme.spaceS
        Label {
            text: qsTr("Where should the entries go?")
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        TesseraRadio {
            objectName: "importPlaceFolders"
            text: qsTr("Keep folders as groups")
            checked: importExport.placement === "folders"
            enabled: !importExport.busy
            onClicked: importExport.placement = "folders"
        }
        TesseraRadio {
            objectName: "importPlaceGroup"
            text: qsTr("Put everything in one group")
            checked: importExport.placement === "group"
            enabled: !importExport.busy
            onClicked: importExport.placement = "group"
        }
        TesseraTextField {
            objectName: "importGroupName"
            label: qsTr("Group name")
            Layout.fillWidth: true
            visible: importExport.placement === "group"
            text: importExport.groupName
            onTextChanged: importExport.groupName = text
        }
        TesseraRadio {
            objectName: "importPlaceNone"
            text: qsTr("No group")
            checked: importExport.placement === "none"
            enabled: !importExport.busy
            onClicked: importExport.placement = "none"
        }
        OverlayButton {
            objectName: "importConfirmButton"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Import")
            enabled: !importExport.busy
            onClicked: importExport.requestImport()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "summary"
        Layout.fillWidth: true
        spacing: theme.spaceS
        Label {
            objectName: "importSummaryText"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
            text: importExport.summaryText
        }
        Label {
            objectName: "importGroupsText"
            visible: importExport.groupsText.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            text: importExport.groupsText
        }
        RowLayout {
            visible: importExport.healthCounts.length > 0
            Layout.fillWidth: true
            spacing: theme.spaceM
            Label {
                objectName: "importHealthCounts"
                Layout.alignment: Qt.AlignVCenter
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
                text: importExport.healthCounts
            }
            OverlayButton {
                objectName: "openHealth"
                variant: "quiet"
                flush: true
                fontSize: theme.fontSmall
                Layout.alignment: Qt.AlignVCenter
                text: qsTr("Review")
                onClicked: importExport.healthRequested()
            }
        }
        Repeater {
            model: importExport.report.skipped || []
            Label {
                objectName: "importResultNotice"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
                text: qsTr("“%1” was not imported: %2").arg(modelData.title).arg(importExport.skipReasonText(modelData.reason))
            }
        }
        OverlayButton {
            objectName: "importDoneButton"
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Done")
            onClicked: importExport.onboarding ? importExport.finishOnboarding() : importExport.reset()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "exportCredentials"
        Layout.fillWidth: true
        spacing: theme.spaceS
        Label {
            text: qsTr("Export")
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            text: qsTr("Master password")
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        TesseraTextField {
            objectName: "exportPassword"
            label: qsTr("Master password")
            Layout.fillWidth: true
            echoMode: TextInput.Password
            text: importExport.password
            onTextChanged: importExport.password = text
            onAccepted: importExport.openExportDialog()
        }
        IssueBlock {
            prefix: "export"
            visible: importExport.issueTitle.length > 0 || importExport.issueLine.length > 0
            titleText: importExport.issueTitle
            lineText: importExport.exportThrottled && importExport.throttleSeconds > 0 ? importExport.throttleMessage : importExport.issueLine
            steps: importExport.issueSteps
            expanded: importExport.issueHow
            onToggled: importExport.issueHow = !importExport.issueHow
        }
        OverlayButton {
            objectName: "exportChooseButton"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Choose file and export…")
            enabled: !importExport.busy && importExport.password.length > 0 && importExport.throttleSeconds === 0
            onClicked: importExport.openExportDialog()
        }
    }

    FileDialog {
        id: importFileDialog
        title: importExport.sourceTitle(importExport.source)
        fileMode: FileDialog.OpenFile
        onAccepted: importExport.pickFile(importExport.localPath(selectedFile))
    }

    FileDialog {
        id: importKeyDialog
        title: qsTr("Key file")
        fileMode: FileDialog.OpenFile
        onAccepted: importExport.pickKeyFile(importExport.localPath(selectedFile))
    }

    FileDialog {
        id: exportSaveDialog
        objectName: "exportSaveDialog"
        title: qsTr("Export")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "tessera"
        nameFilters: ["Tessera (*.tessera)"]
        options: FileDialog.DontConfirmOverwrite
        currentFolder: StandardPaths.writableLocation(StandardPaths.HomeLocation)
        onAccepted: importExport.chooseExportFile(importExport.localPath(selectedFile))
    }

    AppDialog {
        id: replaceExportDialog
        objectName: "exportReplaceDialog"
        visible: importExport.replaceOpen
        title: qsTr("Replace %1?").arg(importExport.baseName(importExport.pendingExportPath))
        titleObjectName: "exportReplaceTitle"
        message: qsTr("%1 already exists in %2. The backup will overwrite it.").arg(importExport.baseName(importExport.pendingExportPath)).arg(importExport.folderName(importExport.pendingExportPath))
        messageObjectName: "exportReplaceText"
        acceptText: qsTr("Replace")
        acceptVariant: "danger"
        rejectText: qsTr("Cancel")
        acceptObjectName: "exportReplaceConfirm"
        rejectObjectName: "exportReplaceCancel"
        onAccepted: importExport.confirmReplaceExport()
        onClosed: if (importExport.replaceOpen) importExport.cancelReplaceExport()
    }

    Dialog {
        id: rowPreviewDialog
        objectName: "importPreviewDialog"
        visible: importExport.rowOpen
        parent: Overlay.overlay
        modal: true
        padding: theme.dialogPadding
        width: Math.min(560, parent ? parent.width - 48 : 560)
        x: parent ? Math.round((parent.width - width) / 2) : 0
        y: parent ? Math.round((parent.height - height) / 2) : 0
        header: null
        footer: null
        closePolicy: Popup.CloseOnEscape
        onClosed: importExport.closeRow()

        Overlay.modal: Rectangle { color: theme.scrim }

        background: Rectangle {
            radius: theme.radiusL
            color: theme.window
            border.width: 1
            border.color: theme.mid
        }

        contentItem: ColumnLayout {
            objectName: "importPreviewSheet"
            spacing: theme.spaceL

            RowLayout {
                Layout.fillWidth: true
                spacing: theme.spaceM
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceXxs
                    Label {
                        objectName: "importPreviewTitle"
                        Layout.fillWidth: true
                        text: importExport.rowTitle
                        color: theme.windowText
                        font.pixelSize: theme.fontTitle
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Label {
                        objectName: "importPreviewStatus"
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: importExport.rowOpen ? importExport.statusText(importExport.rowDetails) : ""
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }
                }
                OverlayButton {
                    objectName: "importPreviewShow"
                    variant: "quiet"
                    visible: importExport.rowOpen && importExport.hasProtected(importExport.rowDetails)
                    text: importExport.rowRevealed ? qsTr("Hide") : qsTr("Show")
                    onClicked: importExport.askCheck()
                }
            }

            ColumnLayout {
                visible: importExport.rowAsking
                Layout.fillWidth: true
                spacing: theme.spaceS
                Label {
                    objectName: "importPreviewQuickText"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: importExport.hiddenSpace ? qsTr("Hidden fields cannot be shown in this space yet") : qsTr("Enter the master password to show hidden fields")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceS
                    TesseraTextField {
                        objectName: "importPreviewCheckPassword"
                        visible: !importExport.hiddenSpace
                        label: qsTr("Master password")
                        Layout.fillWidth: true
                        echoMode: TextInput.Password
                        text: importExport.rowPassword
                        enabled: !importExport.rowChecking
                        onTextChanged: importExport.rowPassword = text
                        onAccepted: importExport.submitCheck()
                    }
                    OverlayButton {
                        objectName: "importPreviewCheckConfirm"
                        variant: "primary"
                        text: qsTr("Show")
                        visible: !importExport.hiddenSpace
                        enabled: !importExport.rowChecking && importExport.rowPassword.length > 0 && importExport.throttleSeconds === 0
                        onClicked: importExport.submitCheck()
                    }
                }
                Label {
                    objectName: "importPreviewCheckError"
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: importExport.rowThrottled && importExport.throttleSeconds > 0 ? importExport.throttleMessage : importExport.rowCheckError
                    color: theme.danger
                    font.pixelSize: theme.fontCaption
                    wrapMode: Text.WordWrap
                }
            }

            ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(340, body.implicitHeight)
                clip: true
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                contentWidth: availableWidth

                ColumnLayout {
                    id: body
                    width: parent ? parent.width : 500
                    spacing: theme.spaceM

                    Label {
                        objectName: "importPreviewLoading"
                        visible: importExport.rowDetails.key === undefined
                        text: qsTr("Loading…")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }

                    ColumnLayout {
                        visible: importExport.rowDetails.existing !== undefined
                        Layout.fillWidth: true
                        spacing: theme.spaceS
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceM
                            Item { Layout.preferredWidth: 110 }
                            Label {
                                Layout.fillWidth: true
                                text: qsTr("In Tessera")
                                color: theme.placeholderText
                                font.pixelSize: theme.fontTiny
                            }
                            Label {
                                Layout.fillWidth: true
                                text: qsTr("In the file")
                                color: theme.placeholderText
                                font.pixelSize: theme.fontTiny
                            }
                        }
                        Repeater {
                            model: importExport.rowDetails.existing !== undefined ? importExport.previewNames(importExport.rowDetails) : []
                            ColumnLayout {
                                required property string modelData
                                Layout.fillWidth: true
                                spacing: theme.spaceS
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceM
                                    Label {
                                        Layout.preferredWidth: 110
                                        text: importExport.fieldLabel(modelData)
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontCaption
                                    }
                                    Label {
                                        objectName: "importPreviewExisting:" + modelData
                                        Layout.fillWidth: true
                                        wrapMode: Text.WrapAnywhere
                                        text: importExport.fieldText(importExport.findField(importExport.rowDetails.existing ? importExport.rowDetails.existing.fields : [], modelData))
                                        color: theme.windowText
                                        font.pixelSize: theme.fontSmall
                                    }
                                    Label {
                                        objectName: "importPreviewFile:" + modelData
                                        Layout.fillWidth: true
                                        wrapMode: Text.WrapAnywhere
                                        text: importExport.fieldText(importExport.findField(importExport.rowDetails.fields, modelData))
                                        color: theme.windowText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                            }
                        }
                    }

                    Repeater {
                        model: importExport.rowDetails.existing === undefined && importExport.rowDetails.fields !== undefined ? importExport.rowDetails.fields : []
                        ColumnLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs
                            Label {
                                text: importExport.fieldLabel(modelData.name)
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                            Label {
                                objectName: "importPreviewField:" + modelData.name
                                Layout.fillWidth: true
                                wrapMode: Text.WrapAnywhere
                                text: importExport.fieldText(modelData)
                                color: theme.windowText
                                font.pixelSize: theme.fontSmall
                            }
                        }
                    }

                    ColumnLayout {
                        visible: (importExport.rowDetails.history || []).length > 0
                        Layout.fillWidth: true
                        spacing: theme.spaceS
                        Label {
                            objectName: "importPreviewHistory"
                            text: qsTr("History") + " · " + ((importExport.rowDetails.history || []).length)
                            color: theme.windowText
                            font.pixelSize: theme.fontBody
                            font.weight: Font.DemiBold
                        }
                        Repeater {
                            model: importExport.rowDetails.history || []
                            ColumnLayout {
                                required property var modelData
                                required property int index
                                objectName: "importPreviewVersion:" + index
                                Layout.fillWidth: true
                                spacing: theme.spaceXxs
                                Label {
                                    text: importExport.versionTime(modelData.at)
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontCaption
                                }
                                Repeater {
                                    model: modelData.fields || []
                                    RowLayout {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        spacing: theme.spaceM
                                        Label {
                                            Layout.preferredWidth: 110
                                            text: importExport.fieldLabel(modelData.name)
                                            color: theme.placeholderText
                                            font.pixelSize: theme.fontCaption
                                        }
                                        Label {
                                            objectName: "importPreviewVersionField:" + modelData.name
                                            Layout.fillWidth: true
                                            wrapMode: Text.WrapAnywhere
                                            text: importExport.fieldText(modelData)
                                            color: theme.windowText
                                            font.pixelSize: theme.fontSmall
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: theme.spaceM
                Item { Layout.fillWidth: true }
                OverlayButton {
                    objectName: "importPreviewClose"
                    text: qsTr("Close")
                    onClicked: rowPreviewDialog.close()
                }
            }
        }
    }
}
