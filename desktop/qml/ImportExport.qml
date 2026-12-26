import QtCore
import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import "Files.js" as Files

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
    property int lostFiles: 0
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
    property string rowKey: ""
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
    property int importCurrent: 0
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
    property bool reportUndone: false
    property bool undoChecking: false
    property var undoPreview: ({})
    property bool undoPending: false
    property bool undoConfirmOpen: false
    property string resultError: ""
    property int fileDialogRequest: 0
    property string fileDialogPurpose: ""
    readonly property real boundHeight: embedded ? height : maxHeight
    readonly property real availableHeight: Math.max(160, boundHeight - headerRow.implicitHeight - spacing)
    function stageHeight(needed) {
        return embedded ? availableHeight : Math.min(availableHeight, needed)
    }
    spacing: theme.spaceM

    signal closeRequested()
    signal onboardingFinished()
    signal previewRequested(string path, string password, string keyFile, int request)
    signal rowPreviewRequested(string path, string password, string keyFile, string key)
    signal verifyRequested(string password)
    signal importRequested(string path, string password, string keyFile, string placement, string group, int request)
    signal exportRequested(string password, string path, int request)
    signal healthRequested()
    signal notify(string message)
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)
    signal entryRequested(string path)
    signal fileChooseRequested(string kind, string title, string name, int request)

    TesseraPalette { id: theme }

    component ImportFacts: ColumnLayout {
        id: facts
        property string prefix: ""
        Layout.fillWidth: true
        spacing: theme.spaceXs
        Label {
            objectName: facts.prefix + "Origin"
            Layout.fillWidth: true
            text: importExport.originLine()
            elide: Text.ElideMiddle
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            objectName: facts.prefix + "Counts"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: importExport.previewSummaryText()
            color: theme.windowText
            font.pixelSize: theme.fontSmall
        }
        Label {
            objectName: facts.prefix + "Fates"
            visible: text.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: importExport.previewFates()
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
    }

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
            color: issueRoot.titleText.length > 0 ? theme.placeholderText : theme.danger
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
        OverlayButton {
            objectName: differenceRoot.prefix
            variant: "quiet"
            flush: true
            alignLeft: true
            compact: true
            fontSize: theme.fontSmall
            Layout.fillWidth: true
            iconName: differenceRoot.open ? "chevronDown" : "chevronRight"
            iconSize: 12
            text: differenceRoot.caption + " · " + differenceRoot.rows.length
            onClicked: differenceRoot.toggled()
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
                Layout.leftMargin: theme.spaceXxl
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
            color: sourceRow.activeFocus && theme.keyboard ? theme.selection : sourceRow.hovered ? theme.midlight : "transparent"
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

    component ResultRow: Button {
        id: resultRow
        property var entry: null
        property bool last: false
        readonly property string title: entry ? entry.title : ""
        readonly property string group: entry && entry.group ? entry.group : ""
        readonly property string outcome: importExport.outcomeText(entry ? entry.outcome : "")
        objectName: "importResultRow:" + (entry ? entry.id : "")
        Layout.fillWidth: true
        implicitHeight: Math.max(44, resultLines.implicitHeight + 2 * theme.spaceS)
        padding: 0
        hoverEnabled: true
        focusPolicy: Qt.StrongFocus
        Accessible.role: Accessible.Button
        Accessible.name: [title, group, outcome].filter(function (part) { return part.length > 0 }).join(", ")
        background: Rectangle {
            color: resultRow.activeFocus && theme.keyboard ? theme.selection : resultRow.hovered ? theme.midlight : "transparent"
            Rectangle {
                visible: !resultRow.last
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.leftMargin: theme.spaceXl
                anchors.rightMargin: theme.spaceXl
                height: 1
                color: theme.mid
            }
        }
        contentItem: Item {
            implicitHeight: resultRow.implicitHeight
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: theme.spaceXl
                anchors.rightMargin: theme.spaceXl
                spacing: theme.spaceL
                ColumnLayout {
                    id: resultLines
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 0
                    Label {
                        Layout.fillWidth: true
                        text: resultRow.title
                        color: theme.windowText
                        font.pixelSize: theme.fontBody
                        elide: Text.ElideRight
                    }
                    Label {
                        objectName: "importResultGroup:" + (resultRow.entry ? resultRow.entry.id : "")
                        visible: text.length > 0
                        Layout.fillWidth: true
                        text: resultRow.group
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                        elide: Text.ElideRight
                    }
                }
                Label {
                    objectName: "importResultOutcome:" + (resultRow.entry ? resultRow.entry.id : "")
                    Layout.alignment: Qt.AlignVCenter
                    text: resultRow.outcome
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
            }
        }
        onClicked: importExport.entryRequested(resultRow.entry ? resultRow.entry.id : "")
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

    function cancel() {
        clearIssue()
        keyHint = false
        if (importExport.onboarding) {
            finishOnboarding()
        } else {
            reset()
        }
    }

    function back() {
        if (undoConfirmOpen) {
            undoConfirmOpen = false
            return
        }
        if (replaceOpen) {
            cancelReplaceExport()
            return
        }
        if (rowOpen) {
            closeRow()
            return
        }
        if (busy) {
            return
        }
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
        fileDialogRequest = 0
        fileDialogPurpose = ""
        reportUndone = false
        undoChecking = false
        undoPreview = ({})
        undoPending = false
        undoConfirmOpen = false
        resultError = ""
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
        onboardingFinished()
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
        case "import_source_firefox_subtitle": return qsTr("Firefox → Passwords → Export")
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

    function restrictedSteps() {
        return [
            qsTr("Open Bitwarden → Settings → Export vault"),
            qsTr("Choose File format: JSON and “Password protected”"),
            qsTr("Enter a file password and export")
        ]
    }

    function openFailed(message, kind, request) {
        if (request !== undefined && request >= 0 && request !== previewCurrent && request !== importCurrent) {
            return
        }
        const importing = request !== undefined && request >= 0 && request === importCurrent
        if (importing) {
            importCurrent = 0
        }
        previewCurrent = 0
        previewPending = false
        if (kind === "busy" || kind === "storage") {
            showIssue("", message, [])
            if (importing) {
                stage = "placement"
            }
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
                if (stage === "credentials") {
                    showIssue("", qsTr("Enter the password this file was made with."), [])
                } else {
                    clearIssue()
                }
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
        fileName = Files.name(path)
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
        if (!filePath) return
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
        lostFiles = (value.warnings || []).filter(warning => warning.kind === "lost-attachments").length
        const rows = value.rows || []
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
        case "card.billing.name": return qsTr("Name")
        case "card.billing.email": return qsTr("Email")
        case "card.billing.phone": return qsTr("Phone")
        case "card.billing.line1": return qsTr("Address line 1")
        case "card.billing.line2": return qsTr("Address line 2")
        case "card.billing.city": return qsTr("City")
        case "card.billing.region": return qsTr("State or region")
        case "card.billing.postal": return qsTr("Postal code")
        case "card.billing.country": return qsTr("Country")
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
        rowKey = row ? row.key : ""
        rowPreviewRequested(filePath, password, keyFilePath, rowKey)
    }

    function setRowDetails(answer) {
        if (!rowOpen || answer.key !== rowKey) return
        rowDetails = answer.details || ({})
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

    function groupNameMissing() {
        return placement === "group" && groupName.trim().length === 0
    }

    function requestImport() {
        if (!busy && filePath && !groupNameMissing()) {
            clearIssue()
            importCurrent = newRequest()
            importRequested(filePath, password, keyFilePath, placement, groupName.trim(), importCurrent)
        }
    }

    function requestUndo() {
        if (!hasUndo() || undoChecking || undoPending) {
            return
        }
        undoChecking = true
        undoPreview = ({})
        resultError = ""
        undoPreviewRequested(report.activity)
    }

    function setUndoPreview(id, preview) {
        if (!undoChecking || id !== report.activity) {
            return false
        }
        undoChecking = false
        undoPreview = preview || ({})
        undoConfirmOpen = true
        return true
    }

    function confirmUndoImport() {
        if (undoPending || !report.activity || !undoImportDialog.canUndo) {
            return
        }
        undoConfirmOpen = false
        undoPending = true
        resultError = ""
        undoImportRequested(report.activity)
    }

    function setImportUndone(id) {
        if (!report.activity || id !== report.activity) {
            return false
        }
        undoPending = false
        undoChecking = false
        undoConfirmOpen = false
        reportUndone = true
        resultError = ""
        return true
    }

    function setActivityFailed(id, message) {
        if (!report.activity || id !== report.activity || !(undoChecking || undoPending)) {
            return false
        }
        undoChecking = false
        undoPending = false
        undoConfirmOpen = false
        resultError = message || qsTr("Could not undo the import")
        return true
    }

    function setReport(value, request) {
        if (request !== undefined && request >= 0 && request !== importCurrent) {
            return
        }
        importCurrent = 0
        report = value || ({})
        preview = ({})
        password = ""
        keyFilePath = ""
        keyHint = false
        clearIssue()
        reportUndone = false
        undoChecking = false
        undoPreview = ({})
        undoPending = false
        undoConfirmOpen = false
        resultError = ""
        stage = "summary"
        if (visible) {
            importDoneButton.forceActiveFocus()
        }
    }

    function originLine() {
        return [sourceTitle(source), fileName].filter(part => part.length > 0).join(" · ")
    }

    function lostFilesLine(count) {
        return count > 0 ? qsTr("Have attached files that are not imported, keep the old file: %1").arg(count) : ""
    }

    function previewFates() {
        const fates = [
            [previewUpdateRows, qsTr("Change an entry you have, its old values go to History: %1")],
            [previewConflictRows, qsTr("Differ from an entry you have, both are kept: %1")],
            [previewAlreadyRows, qsTr("Already in Tessera, not imported again: %1")],
            [previewRecycleRows, qsTr("In the recycle bin of the file, not imported: %1")],
            [preview.skipped || [], qsTr("Cannot be imported: %1")]
        ]
        return fates.filter(fate => fate[0].length > 0).map(fate => fate[1].arg(fate[0].length)).concat(lostFilesLine(lostFiles)).filter(line => line.length > 0).join("\n")
    }

    function previewSummaryText() {
        const counts = previewCounts(preview)
        if (counts.length > 0) return counts.charAt(0).toUpperCase() + counts.slice(1)
        return qsTr("The file holds nothing new")
    }

    function reportLine() {
        const total = (report.added || 0) + (report.replaced || 0) + (report.copied || 0) + (report.updated || 0)
        if (total === 0) return qsTr("The file holds nothing new")
        return total === 1 ? qsTr("1 entry imported") : qsTr("%1 entries imported").arg(total)
    }

    function countsLine() {
        const added = Number(report.added || 0)
        const updated = Number(report.replaced || 0) + Number(report.updated || 0)
        const copied = Number(report.copied || 0)
        const skipped = Number(report.skipped_user || 0) + Number(report.skipped_copies || 0) + Number(report.skipped_recycle || 0) + (report.skipped || []).length
        const parts = []
        if (added > 0) parts.push(qsTr("%1 new").arg(added))
        if (updated > 0) parts.push(qsTr("%1 updated").arg(updated))
        if (copied > 0) parts.push(qsTr("%1 copied").arg(copied))
        if (skipped > 0) parts.push(qsTr("%1 skipped").arg(skipped))
        return parts.join(" · ")
    }

    function skippedLine() {
        const user = Number(report.skipped_user || 0)
        const duplicates = Number(report.skipped_copies || 0)
        const recycle = Number(report.skipped_recycle || 0)
        const parts = []
        if (user > 0) parts.push(qsTr("%1 skipped by you").arg(user))
        if (duplicates > 0) parts.push(duplicates === 1 ? qsTr("1 duplicate skipped") : qsTr("%1 duplicates skipped").arg(duplicates))
        if (recycle > 0) parts.push(recycle === 1 ? qsTr("1 entry left in the recycle bin") : qsTr("%1 entries left in the recycle bin").arg(recycle))
        return parts.join(" · ")
    }

    function importedRows() {
        return report.imported || []
    }

    function hasUndo() {
        if (!report.activity || reportUndone) {
            return false
        }
        const total = Number(report.added || 0) + Number(report.replaced || 0) + Number(report.copied || 0) + Number(report.updated || 0)
        return total > 0 || importedRows().length > 0
    }

    function undoneText() {
        const entries = Number(undoPreview.entries || 0)
        const restored = Number(undoPreview.restored || 0)
        const groups = undoPreview.groups || []
        const parts = []
        if (entries > 0) {
            parts.push(entries === 1 ? qsTr("1 entry moved to the trash. It can be restored for 30 days.") : qsTr("%1 entries moved to the trash. They can be restored for 30 days.").arg(entries))
        }
        if (restored > 0) {
            parts.push(restored === 1 ? qsTr("1 entry went back to its previous version.") : qsTr("%1 entries went back to their previous version.").arg(restored))
        }
        if (groups.length === 1) {
            parts.push(qsTr("The group %1 was removed.").arg(groups[0]))
        } else if (groups.length > 1) {
            parts.push(qsTr("The groups %1 were removed.").arg(groups.join(", ")))
        }
        return parts.join(" ")
    }

    function outcomeText(outcome) {
        switch (outcome) {
        case "new": return qsTr("New")
        case "updated": return qsTr("Updated")
        case "copied": case "renamed": return qsTr("Copied")
        default: return ""
        }
    }

    function groupsLine() {
        const names = report.group_names || []
        if (names.length === 0) {
            const groups = report.groups || 0
            if (groups <= 0) return ""
            return groups === 1 ? qsTr("1 group") : qsTr("%1 groups").arg(groups)
        }
        const created = report.created_group_names || []
        const allNew = names.every(function (name) { return created.indexOf(name) >= 0 })
        if (allNew) {
            return names.length === 1 ? qsTr("New group: %1").arg(names[0]) : qsTr("New groups: %1").arg(names.join(", "))
        }
        if (created.length > 0) {
            const existing = names.filter(function (name) { return created.indexOf(name) < 0 })
            const parts = []
            if (existing.length === 1) {
                parts.push(qsTr("In the group %1").arg(existing[0]))
            } else if (existing.length > 1) {
                parts.push(qsTr("In groups: %1").arg(existing.join(", ")))
            }
            parts.push(created.length === 1 ? qsTr("New group: %1").arg(created[0]) : qsTr("New groups: %1").arg(created.join(", ")))
            return parts.join(" · ")
        }
        return names.length === 1 ? qsTr("In the group %1").arg(names[0]) : qsTr("In groups: %1").arg(names.join(", "))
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

    function chooseSource() {
        reset()
        stage = "source"
    }

    function openFile(path) {
        reset()
        source = "tessera"
        filePath = path
        fileName = Files.name(path)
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
        const home = homeFolder()
        exportSaveDialog.currentFolder = home
        exportSaveDialog.selectedFile = home.replace(/\/+$/, "") + "/" + exportDefaultName()
    }

    function homeFolder() {
        return StandardPaths.writableLocation(StandardPaths.HomeLocation)
    }

    function sourceFolder() {
        const downloads = StandardPaths.locate(StandardPaths.DownloadLocation, "", StandardPaths.LocateDirectory)
        return String(downloads).length > 0 ? downloads : homeFolder()
    }

    function requestFile(kind, title, name, purpose) {
        if (fileDialogRequest !== 0) {
            return
        }
        fileDialogRequest = newRequest()
        fileDialogPurpose = purpose
        fileChooseRequested(kind, title, name, fileDialogRequest)
    }

    function chooseTitle() {
        return qsTr("%1: choose the file to import").arg(sourceTitle(source))
    }

    function pickImportFile() {
        requestFile("open", chooseTitle(), "", "import")
    }

    function pickKeyFileDialog() {
        requestFile("open", qsTr("Key file"), "", "key")
    }

    function openFallbackDialog(purpose) {
        if (purpose === "export") {
            prepareExportDialog()
            exportSaveDialog.open()
        } else if (purpose === "key") {
            importKeyDialog.currentFolder = sourceFolder()
            importKeyDialog.open()
        } else if (purpose === "import") {
            importFileDialog.currentFolder = sourceFolder()
            importFileDialog.open()
        }
    }

    function setFileChosen(request, path, error) {
        if (request !== fileDialogRequest || fileDialogPurpose === "") {
            return
        }
        const purpose = fileDialogPurpose
        fileDialogRequest = 0
        fileDialogPurpose = ""
        if (error && error.length > 0) {
            openFallbackDialog(purpose)
            return
        }
        if (!path) {
            return
        }
        if (purpose === "import") {
            pickFile(path)
        } else if (purpose === "key") {
            pickKeyFile(path)
        } else if (purpose === "export") {
            chooseExportFile(path, true)
        }
    }

    function openExportDialog() {
        if (exportPath === "" && password.length > 0 && !busy) {
            requestFile("save", qsTranslate("ImportTitle", "Export"), exportDefaultName(), "export")
        }
    }

    function chooseExportFile(path, confirmed) {
        if (!busy && exportPath === "" && password.length > 0) {
            const target = tesseraPath(path)
            const asked = confirmed === true && target === path
            const exists = !asked && importExport.fileExists ? importExport.fileExists(target) : false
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

    onStageChanged: {
        if (stage === "credentials" && visible) {
            Qt.callLater(() => importPassword.forceActiveFocus())
        } else if (stage === "exportCredentials" && visible) {
            Qt.callLater(() => exportPassword.forceActiveFocus())
        }
    }

    onIssueLineChanged: {
        if (issueLine.length === 0) {
            return
        }
        if (stage === "credentials") {
            importPassword.selectAll()
        } else if (stage === "exportCredentials") {
            exportPassword.selectAll()
        }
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

    Keys.onPressed: function(event) {
        if (event.key === Qt.Key_Escape) {
            importExport.back()
            event.accepted = true
        }
    }

    PageHeader {
        id: headerRow
        title: importExport.stage === "home"
            ? qsTr("Import and export")
            : importExport.stage === "exportCredentials"
                ? qsTranslate("ImportTitle", "Export")
                : qsTranslate("ImportTitle", "Import")
        titleObjectName: "importExportTitle"
        back: true
        backObjectName: "importExportBack"
        backEnabled: !importExport.busy
        onBackRequested: importExport.back()
        OverlayButton {
            objectName: "importExportCancel"
            visible: importExport.stage !== "home" && importExport.stage !== "summary"
            text: qsTr("Cancel")
            enabled: !importExport.busy
            onClicked: importExport.cancel()
        }
    }

    Item {
        visible: importExport.stage === "home"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
            spacing: theme.spaceM

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: homeColumn.implicitHeight
                radius: theme.radiusM
                color: theme.base
                border.width: 1
                border.color: theme.mid
                clip: true

                ColumnLayout {
                    id: homeColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    spacing: 0

                    SettingsActionRow {
                        objectName: "importButton"
                        iconName: "plus"
                        text: qsTr("Import from a file…")
                        enabled: !importExport.busy
                        onClicked: importExport.stage = "source"
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.leftMargin: theme.spaceXl
                        Layout.rightMargin: theme.spaceXl
                        Layout.preferredHeight: 1
                        color: theme.mid
                    }

                    SettingsActionRow {
                        objectName: "exportTesseraButton"
                        iconName: "open"
                        text: qsTr("Export…")
                        enabled: !importExport.busy
                        onClicked: importExport.startExport()
                    }
                }
            }

            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("An export is encrypted with your master password and keeps everything in the vault, including earlier versions.")
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
        }
    }

    Item {
        visible: importExport.stage === "source"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
            spacing: theme.spaceM
            Label {
                text: qsTr("Where do your passwords come from?")
                color: theme.windowText
                font.pixelSize: theme.fontBody
            }
            ScrollView {
                id: sourceScroll
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(sourcePanel.implicitHeight, Math.max(80, importExport.availableHeight - 32))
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
                                        color: otherBrowsersButton.activeFocus && theme.keyboard ? theme.selection : otherBrowsersButton.hovered ? theme.midlight : "transparent"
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
    }

    Item {
        visible: importExport.stage === "profile"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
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
                Layout.preferredHeight: Math.min(profileButtons.implicitHeight, Math.max(80, importExport.availableHeight - 48))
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
    }

    Item {
        visible: importExport.stage === "pick"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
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
                variant: "primary"
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                text: qsTr("Choose another file")
                enabled: !importExport.busy
                onClicked: importExport.pickImportFile()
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
                    sourceSize.width: Math.ceil(26 * Screen.devicePixelRatio)
                    sourceSize.height: Math.ceil(26 * Screen.devicePixelRatio)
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
                variant: "primary"
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                text: importExport.fileName ? qsTr("Choose another file") : qsTr("Choose file…")
                enabled: !importExport.busy
                onClicked: importExport.pickImportFile()
            }
        }
    }

    Item {
        visible: importExport.stage === "credentials"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
            spacing: theme.spaceM
            RowLayout {
                Layout.fillWidth: true
                spacing: theme.spaceL
                Image {
                    objectName: "importFileNameIcon"
                    source: importExport.fileIcon(importExport.source)
                    sourceSize.width: Math.ceil(26 * Screen.devicePixelRatio)
                    sourceSize.height: Math.ceil(26 * Screen.devicePixelRatio)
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
                    text: qsTr("Key file: %1").arg(Files.name(importExport.keyFilePath))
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
                onClicked: importExport.pickKeyFileDialog()
            }
            OverlayButton {
                objectName: "importPreviewButton"
                variant: "primary"
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                text: importExport.onboarding ? qsTr("Continue") : qsTr("Preview")
                enabled: !importExport.busy && importExport.filePath !== ""
                onClicked: importExport.requestPreview()
            }
        }
    }

    Item {
        visible: importExport.stage === "preview" && !importExport.busy
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(previewStage.implicitHeight)

        ColumnLayout {
        id: previewStage
        anchors.fill: parent
        spacing: theme.spaceS
        Label {
            text: qsTr("Check what will be imported")
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        ImportFacts { prefix: "importPreview"; Layout.bottomMargin: theme.spaceS }
        ScrollView {
            id: previewScroll
            objectName: "importPreviewScroll"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 80
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical: TesseraScrollBar {
                parent: previewScroll
                x: previewScroll.mirrored ? 0 : previewScroll.width - width
                y: previewScroll.topPadding
                height: previewScroll.availableHeight
            }
            ColumnLayout {
                id: previewColumn
                width: previewScroll.availableWidth
                spacing: theme.spaceS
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
            }
        }
        OverlayButton {
            objectName: "importNextButton"
            visible: importExport.preview.total > 0
            variant: "primary"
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
                onClicked: importExport.pickImportFile()
            }
        }
        }
    }

    Item {
        visible: importExport.stage === "placement"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
            spacing: theme.spaceS
            ImportFacts { prefix: "importPlace"; Layout.bottomMargin: theme.spaceXl }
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
                onAccepted: importExport.requestImport()
            }
            SteadyLabel {
                objectName: "importGroupNameHint"
                live: importExport.stage === "placement" && importExport.placement === "group"
                wanted: importExport.groupNameMissing() ? qsTr("Enter a group name to import into one group.") : ""
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            TesseraRadio {
                objectName: "importPlaceNone"
                text: qsTr("No group")
                checked: importExport.placement === "none"
                enabled: !importExport.busy
                onClicked: importExport.placement = "none"
            }
            IssueBlock {
                prefix: "importPlace"
                visible: importExport.issueTitle.length > 0 || importExport.issueLine.length > 0
                titleText: importExport.issueTitle
                lineText: importExport.issueLine
            }
            OverlayButton {
                objectName: "importConfirmButton"
                variant: "primary"
                Layout.topMargin: theme.spaceXl
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                text: qsTr("Import")
                enabled: !importExport.busy && !importExport.groupNameMissing()
                onClicked: importExport.requestImport()
            }
        }
    }

    Item {
        visible: importExport.stage === "summary"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(summaryColumn.implicitHeight)

        ScrollView {
            id: summaryScroll
            anchors.fill: parent
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical: TesseraScrollBar {
                parent: summaryScroll
                x: summaryScroll.mirrored ? 0 : summaryScroll.width - width
                y: summaryScroll.topPadding
                height: summaryScroll.availableHeight
            }

            Item {
                width: summaryScroll.availableWidth
                height: Math.max(summaryScroll.availableHeight, summaryColumn.implicitHeight)

                ColumnLayout {
                    id: summaryColumn
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(Math.max(120, parent.width - 2 * theme.spaceXxl), 520)
                    spacing: theme.spaceM

                    Rectangle {
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: theme.spaceS
                        width: 56
                        height: 56
                        radius: 28
                        color: theme.base
                        border.width: 1
                        border.color: theme.mid
                        Icon {
                            anchors.centerIn: parent
                            name: importExport.reportUndone ? "minus" : "check"
                            color: importExport.reportUndone ? theme.placeholderText : theme.synced
                            size: 28
                        }
                    }
                    Label {
                        objectName: "importSummaryText"
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.windowText
                        font.pixelSize: theme.fontTitle
                        font.weight: Font.DemiBold
                        text: importExport.reportUndone ? qsTr("Import undone") : importExport.reportLine()
                    }
                    Label {
                        objectName: "importCountsText"
                        visible: !importExport.reportUndone && text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                        text: importExport.countsLine()
                    }
                    Label {
                        objectName: "importUndoneText"
                        visible: importExport.reportUndone && text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                        text: importExport.undoneText()
                    }
                    Rectangle {
                        id: resultCard
                        visible: !importExport.reportUndone && importExport.importedRows().length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.min(resultList.contentHeight, 352) + 2
                        radius: theme.radiusM
                        color: theme.base
                        border.width: 1
                        border.color: theme.mid

                        ListView {
                            id: resultList
                            objectName: "importResultList"
                            anchors.fill: parent
                            anchors.margins: 1
                            clip: true
                            spacing: 0
                            model: importExport.importedRows()
                            ScrollBar.vertical: TesseraScrollBar { parent: resultCard; x: parent.width + theme.spaceXs; height: parent.height }
                            delegate: ResultRow {
                                required property var modelData
                                required property int index
                                width: resultList.width
                                entry: modelData
                                last: index === resultList.count - 1
                            }
                        }
                    }
                    Label {
                        objectName: "importGroupsText"
                        visible: !importExport.reportUndone && text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                        text: importExport.groupsLine()
                    }
                    RowLayout {
                        visible: !importExport.reportUndone && importExport.healthText().length > 0
                        Layout.alignment: Qt.AlignHCenter
                        spacing: theme.spaceM
                        Label {
                            objectName: "importHealthCounts"
                            Layout.alignment: Qt.AlignVCenter
                            color: theme.placeholderText
                            font.pixelSize: theme.fontSmall
                            text: importExport.healthText()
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
                    Label {
                        objectName: "importLostFilesText"
                        visible: !importExport.reportUndone && text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.warningText
                        font.pixelSize: theme.fontSmall
                        text: importExport.lostFilesLine(importExport.lostFiles)
                    }
                    Label {
                        objectName: "importSkippedText"
                        visible: !importExport.reportUndone && text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                        text: importExport.skippedLine()
                    }
                    Repeater {
                        model: importExport.reportUndone ? [] : importExport.report.skipped || []
                        Label {
                            objectName: "importResultNotice"
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                            color: theme.placeholderText
                            font.pixelSize: theme.fontCaption
                            text: qsTr("“%1” was not imported: %2").arg(modelData.title).arg(importExport.skipReasonText(modelData.reason))
                        }
                    }
                    Label {
                        objectName: "importResultError"
                        visible: text.length > 0
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: theme.danger
                        font.pixelSize: theme.fontCaption
                        text: importExport.resultError
                    }
                    RowLayout {
                        visible: importExport.undoChecking || importExport.undoPending
                        Layout.alignment: Qt.AlignHCenter
                        spacing: theme.spaceS
                        TesseraBusyIndicator {
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: 20
                            Layout.preferredHeight: 20
                            running: importExport.undoChecking || importExport.undoPending
                        }
                        Label {
                            objectName: "importUndoProgress"
                            Layout.alignment: Qt.AlignVCenter
                            color: theme.placeholderText
                            font.pixelSize: theme.fontSmall
                            text: importExport.undoPending ? qsTr("Undoing the import…") : qsTr("Checking what will move to the trash…")
                        }
                    }
                    RowLayout {
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: theme.spaceXs
                        Layout.bottomMargin: theme.spaceS
                        spacing: theme.spaceM
                        OverlayButton {
                            objectName: "importUndoButton"
                            visible: importExport.hasUndo() && !importExport.undoChecking && !importExport.undoPending
                            enabled: !importExport.busy
                            text: qsTr("Undo import")
                            onClicked: importExport.requestUndo()
                        }
                        OverlayButton {
                            id: importDoneButton
                            objectName: "importDoneButton"
                            variant: "primary"
                            text: qsTr("Done")
                            enabled: !importExport.undoPending
                            onClicked: importExport.onboarding ? importExport.finishOnboarding() : importExport.reset()
                        }
                    }
                }
            }
        }
    }

    Item {
        visible: importExport.stage === "exportCredentials"
        Layout.fillWidth: true
        Layout.preferredHeight: importExport.stageHeight(childrenRect.height)

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            y: importExport.onboarding ? Math.max(0, Math.round((parent.height - height) / 2)) : 0
            spacing: theme.spaceS
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: qsTr("Everything in the vault, including earlier versions. Encrypted with your master password.")
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
            Label {
                objectName: "exportPasswordLabel"
                Layout.topMargin: theme.spaceS
                text: qsTr("Master password")
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            TesseraTextField {
                id: exportPassword
                objectName: "exportPassword"
                label: qsTr("Master password")
                Layout.fillWidth: true
                echoMode: TextInput.Password
                text: importExport.password
                onTextChanged: importExport.password = text
                onAccepted: importExport.openExportDialog()
            }
            SteadyLabel {
                objectName: "exportPasswordHint"
                live: importExport.stage === "exportCredentials"
                wanted: importExport.password.length === 0 && importExport.issueTitle.length === 0 && importExport.issueLine.length === 0 ? qsTr("Enter your master password to export.") : ""
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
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
                variant: "primary"
                Layout.alignment: Qt.AlignLeft
                Layout.fillWidth: false
                text: qsTr("Choose file and export…")
                enabled: !importExport.busy && importExport.password.length > 0 && importExport.throttleSeconds === 0
                onClicked: importExport.openExportDialog()
            }
        }
    }

    FileDialog {
        id: importFileDialog
        objectName: "importFileDialog"
        title: importExport.chooseTitle()
        fileMode: FileDialog.OpenFile
        currentFolder: importExport.sourceFolder()
        onAccepted: importExport.pickFile(Files.localPath(selectedFile))
    }

    FileDialog {
        id: importKeyDialog
        title: qsTr("Key file")
        fileMode: FileDialog.OpenFile
        currentFolder: importExport.sourceFolder()
        onAccepted: importExport.pickKeyFile(Files.localPath(selectedFile))
    }

    FileDialog {
        id: exportSaveDialog
        objectName: "exportSaveDialog"
        title: qsTr("Export")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "tessera"
        nameFilters: ["Tessera (*.tessera)"]
        options: FileDialog.DontConfirmOverwrite
        currentFolder: importExport.homeFolder()
        onAccepted: importExport.chooseExportFile(Files.localPath(selectedFile))
    }

    UndoImportDialog {
        id: undoImportDialog
        objectName: "importUndoDialog"
        visible: importExport.undoConfirmOpen
        preview: importExport.undoPreview
        busy: importExport.busy
        titleObjectName: "importUndoTitle"
        messageObjectName: "importUndoText"
        acceptText: qsTr("Undo import")
        acceptObjectName: "importUndoConfirm"
        rejectObjectName: "importUndoCancel"
        onAccepted: importExport.confirmUndoImport()
        onClosed: importExport.undoConfirmOpen = false
    }

    AppDialog {
        id: replaceExportDialog
        objectName: "exportReplaceDialog"
        visible: importExport.replaceOpen
        title: qsTr("Replace %1?").arg(Files.name(importExport.pendingExportPath))
        titleObjectName: "exportReplaceTitle"
        message: qsTr("%1 already exists in %2. The backup will overwrite it.").arg(Files.name(importExport.pendingExportPath)).arg(Files.folder(importExport.pendingExportPath))
        messageObjectName: "exportReplaceText"
        acceptText: qsTr("Replace")
        acceptVariant: "danger"
        rejectText: qsTr("Cancel")
        acceptObjectName: "exportReplaceConfirm"
        rejectObjectName: "exportReplaceCancel"
        onAccepted: importExport.confirmReplaceExport()
        onClosed: if (importExport.replaceOpen) importExport.cancelReplaceExport()
    }

    TesseraDialog {
        id: rowPreviewDialog
        objectName: "importPreviewDialog"
        visible: importExport.rowOpen
        preferredWidth: 560
        onClosed: importExport.closeRow()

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
                    text: importExport.hiddenSpace ? qsTr("Enter this space's password to show hidden fields") : qsTr("Enter the master password to show hidden fields")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceS
                    TesseraTextField {
                        objectName: "importPreviewCheckPassword"
                        label: importExport.hiddenSpace ? qsTr("Password") : qsTr("Master password")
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
                        enabled: !importExport.rowChecking && importExport.rowPassword.length > 0 && importExport.throttleSeconds === 0
                        onClicked: importExport.submitCheck()
                    }
                }
                SteadyLabel {
                    objectName: "importPreviewCheckError"
                    live: importExport.rowAsking
                    wanted: importExport.rowThrottled && importExport.throttleSeconds > 0 ? importExport.throttleMessage : importExport.rowCheckError
                    color: theme.danger
                    font.pixelSize: theme.fontCaption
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
                            text: qsTr("History · %1").arg((importExport.rowDetails.history || []).length)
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
