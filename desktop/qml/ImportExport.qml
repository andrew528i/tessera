import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

ColumnLayout {
    id: importExport
    property bool busy: false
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
    property string placement: "group"
    property var preview: ({})
    property var report: ({})
    property var sources: []
    property bool browsersExpanded: false
    property var installedSources: sources.filter(function (entry) { return entry && entry.installed === true })
    property var otherSources: sources.filter(function (entry) { return !entry || entry.installed !== true })
    property var toolSources: otherSources.filter(function (entry) { return !entry || !browserOf(entry.id) })
    property var hiddenBrowserSources: otherSources.filter(function (entry) { return entry && browserOf(entry.id) !== "" })
    property real maxHeight: 100000
    spacing: 8

    signal closeRequested()
    signal previewRequested(string path, string password, string keyFile)
    signal importRequested(string path, string password, string keyFile, string placement, string group)
    signal exportRequested(string password, string path)

    TesseraPalette { id: palette }

    function back() {
        if (stage === "home") {
            closeRequested()
        } else if (stage === "source" || stage === "summary" || stage === "exportCredentials") {
            reset()
        } else if (stage === "profile") {
            stage = "source"
        } else if (stage === "pick") {
            stage = "source"
        } else if (stage === "credentials") {
            stage = "pick"
        } else if (stage === "preview") {
            stage = "credentials"
        } else if (stage === "placement") {
            stage = "preview"
        }
    }

    function reset() {
        stage = "home"
        source = ""
        filePath = ""
        fileName = ""
        profiles = []
        keyFilePath = ""
        sourceHelpKey = ""
        password = ""
        exportPath = ""
        groupName = "KeePassXC"
        placement = "group"
        browsersExpanded = false
        preview = ({})
        report = ({})
    }

    function localPath(url) {
        const text = url.toString()
        return decodeURIComponent(text.replace(/^file:\/\//, ""))
    }

    function baseName(path) {
        const parts = path.split("/")
        return parts[parts.length - 1]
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
        case "keepassxc": return qsTr("KeePassXC")
        case "1password": case "onepassword": return qsTr("1Password")
        case "bitwarden": return qsTr("Bitwarden")
        case "apple": return qsTr("Apple Passwords")
        case "firefox-device": return qsTr("Firefox on this computer")
        case "librewolf-device": return qsTr("LibreWolf on this computer")
        case "chrome-device": return qsTr("Chrome on this computer")
        case "chromium-device": return qsTr("Chromium on this computer")
        case "brave-device": return qsTr("Brave on this computer")
        case "vivaldi-device": return qsTr("Vivaldi on this computer")
        case "edge-device": return qsTr("Edge on this computer")
        case "opera-device": return qsTr("Opera on this computer")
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

    function helpKeyForId(id) {
        switch (id) {
        case "keepassxc": return "import_source_keepassxc_subtitle"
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
        case "firefox-device": return qsTr("Firefox on this computer")
        case "librewolf-device": return qsTr("LibreWolf on this computer")
        default:
            if (browserOf(kind)) return qsTr("Pick a %1 export").arg(browserTitle(browserOf(kind)))
            return qsTr("Pick a Tessera backup file")
        }
    }

    function groupFor(id) {
        switch (id) {
        case "keepassxc": return "KeePassXC"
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

    function startImport(kind, helpKey) {
        source = kind === "keepassxc" ? "keepass" : kind
        filePath = ""
        fileName = ""
        profiles = []
        keyFilePath = ""
        sourceHelpKey = helpKey || helpKeyForId(source)
        password = ""
        preview = ({})
        report = ({})
        placement = kind === "tessera" ? "folders" : "group"
        groupName = groupFor(kind)
        stage = "pick"
    }

    function pickSource(item) {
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
            placement = "group"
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
        stage = "pick"
        requestPreview()
    }

    function pickFile(path) {
        filePath = path
        fileName = baseName(path)
        keyFilePath = ""
        password = ""
        if (passwordlessSource()) {
            requestPreview()
        } else {
            stage = "credentials"
        }
    }

    function pickKeyFile(path) {
        keyFilePath = path
    }

    function requestPreview() {
        if (!busy && filePath) {
            previewRequested(filePath, password, keyFilePath)
        }
    }

    function setPreview(value) {
        preview = value
        stage = "preview"
    }

    function continueToPlacement() {
        stage = "placement"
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
        stage = "summary"
    }

    function startExport() {
        password = ""
        exportPath = ""
        stage = "exportCredentials"
    }

    function openFile(path) {
        reset()
        source = "tessera"
        filePath = path
        fileName = baseName(path)
        stage = "credentials"
    }

    function exportDefaultName() {
        const now = new Date()
        const pad = value => String(value).padStart(2, "0")
        return "tessera-" + now.getFullYear() + "-" + pad(now.getMonth() + 1) + "-" + pad(now.getDate()) + ".tessera"
    }

    function tesseraPath(path) {
        return /\.tessera$/i.test(path) ? path : path + ".tessera"
    }

    function chooseExportFile(path) {
        if (!busy && exportPath === "" && password.length > 0) {
            const target = tesseraPath(path)
            exportPath = target
            exportRequested(password, target)
        }
    }

    function finishExport(message) {
        reset()
        if (message) {
            notify(message)
        }
    }

    signal notify(string message)

    focus: true

    component SourceTile: Rectangle {
        id: tile
        property string title: ""
        property string source: ""
        width: 32
        height: 32
        radius: Math.round(width * 0.28)
        clip: true
        color: palette.midlight
        readonly property bool hasImage: tileImage.status === Image.Ready

        Image {
            id: tileImage
            anchors.centerIn: parent
            width: 20
            height: 20
            source: tile.source
            sourceSize.width: 64
            sourceSize.height: 64
            fillMode: Image.PreserveAspectFit
            smooth: true
            mipmap: true
            asynchronous: true
            visible: tile.hasImage
        }

        Label {
            anchors.centerIn: parent
            visible: !tile.hasImage
            text: (tile.title.trim().charAt(0) || "?").toUpperCase()
            color: palette.windowText
            font.pixelSize: 12
            font.weight: Font.DemiBold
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
            color: sourceRow.activeFocus ? palette.selection : sourceRow.hovered ? palette.midlight : "transparent"
        }
        contentItem: Item {
            implicitHeight: 44
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 10
                SourceTile {
                    Layout.alignment: Qt.AlignVCenter
                    title: sourceRow.text
                    source: importExport.sourceIcon(sourceRow.sourceId, sourceRow.sourceLogo, sourceRow.sourceIconPath)
                }
                Label {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: sourceRow.text
                    color: palette.windowText
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }
            }
        }
        ToolTip.text: text
        ToolTip.delay: 500
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        OverlayButton {
            objectName: "importExportBack"
            text: "←"
            Layout.preferredWidth: 40
            enabled: !importExport.busy
            onClicked: importExport.back()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
        }
        Label {
            objectName: "importTitle"
            text: qsTr("Import and export")
            color: palette.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
    }

    ColumnLayout {
        visible: importExport.stage === "home"
        Layout.fillWidth: true
        spacing: 8
        OverlayButton {
            objectName: "importButton"
            Layout.fillWidth: true
            text: qsTr("Import from a file…")
            enabled: !importExport.busy
            onClicked: importExport.stage = "source"
        }
        OverlayButton {
            objectName: "exportTesseraButton"
            Layout.fillWidth: true
            text: qsTr("Export…")
            enabled: !importExport.busy
            onClicked: importExport.startExport()
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Encrypted with your master password. Everything in the vault is kept, including attachments and earlier versions.")
            color: palette.placeholderText
            font.pixelSize: 11
        }
    }

    ColumnLayout {
        visible: importExport.stage === "source"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: qsTr("Where do your passwords come from?")
            color: palette.windowText
            font.pixelSize: 13
        }
        ScrollView {
            id: sourceScroll
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(sourcePanel.implicitHeight, Math.max(64, importExport.maxHeight - 56))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded
            ColumnLayout {
                width: sourceScroll.availableWidth
                spacing: 0
                Rectangle {
                    id: sourcePanel
                    Layout.fillWidth: true
                    Layout.maximumWidth: 600
                    Layout.alignment: Qt.AlignLeft
                    implicitHeight: panelColumn.implicitHeight
                    radius: 8
                    color: palette.base
                    border.width: 1
                    border.color: palette.mid
                    clip: true
                    ColumnLayout {
                        id: panelColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        spacing: 0
                        Label {
                            visible: importExport.installedSources.length > 0
                            Layout.leftMargin: 12
                            Layout.topMargin: 8
                            Layout.bottomMargin: 4
                            text: qsTr("Installed")
                            color: palette.placeholderText
                            font.pixelSize: 11
                        }
                        Repeater {
                            model: importExport.installedSources
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle {
                                    visible: index > 0
                                    Layout.fillWidth: true
                                    Layout.leftMargin: 12
                                    Layout.rightMargin: 12
                                    height: 1
                                    color: palette.mid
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
                            Layout.leftMargin: 12
                            Layout.topMargin: 8
                            Layout.bottomMargin: 4
                            text: qsTr("Other")
                            color: palette.placeholderText
                            font.pixelSize: 11
                        }
                        Repeater {
                            model: importExport.toolSources
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle {
                                    visible: index > 0
                                    Layout.fillWidth: true
                                    Layout.leftMargin: 12
                                    Layout.rightMargin: 12
                                    height: 1
                                    color: palette.mid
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
                                Layout.leftMargin: 12
                                Layout.rightMargin: 12
                                height: 1
                                color: palette.mid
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
                                    color: otherBrowsersButton.activeFocus ? palette.selection : otherBrowsersButton.hovered ? palette.midlight : "transparent"
                                }
                                contentItem: Item {
                                    implicitHeight: 44
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 12
                                        spacing: 10
                                        SourceTile {
                                            Layout.alignment: Qt.AlignVCenter
                                            title: otherBrowsersButton.text
                                            source: Qt.resolvedUrl("icons/source-browser.svg")
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            Layout.alignment: Qt.AlignVCenter
                                            text: otherBrowsersButton.text
                                            color: palette.windowText
                                            font.pixelSize: 13
                                        }
                                        Label {
                                            Layout.alignment: Qt.AlignVCenter
                                            text: "›"
                                            color: palette.placeholderText
                                            font.pixelSize: 17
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
                                    Layout.leftMargin: 12
                                    Layout.rightMargin: 12
                                    height: 1
                                    color: palette.mid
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
        spacing: 8
        Label {
            text: importExport.sourceTitle(importExport.source)
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Choose a profile")
            color: palette.placeholderText
            font.pixelSize: 11
        }
        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(profileButtons.implicitHeight, Math.max(64, importExport.maxHeight - 168))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded
            ColumnLayout {
                id: profileButtons
                width: parent.width
                spacing: 8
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
        spacing: 8
        Label {
            text: importExport.pickLabel(importExport.source)
            color: palette.windowText
            font.pixelSize: 13
        }
        Label {
            visible: importExport.sourceHelpText(importExport.sourceHelpKey).length > 0 && importExport.browserOf(importExport.source) !== ""
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: importExport.sourceHelpText(importExport.sourceHelpKey)
            color: palette.placeholderText
            font.pixelSize: 11
        }
        Label {
            visible: importExport.source.endsWith("-device") && !["firefox-device", "librewolf-device"].includes(importExport.source)
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("%1 keeps your passwords locked on this computer. Export them to a file in %1, then choose it here.").arg(importExport.sourceTitle(importExport.source))
            color: palette.placeholderText
            font.pixelSize: 11
        }
        OverlayButton {
            objectName: "chooseImportFile"
            Layout.fillWidth: true
            text: importExport.fileName ? qsTr("Choose another file…") : qsTr("Choose file…")
            enabled: !importExport.busy
            onClicked: importFileDialog.open()
        }
        Label {
            visible: importExport.fileName !== ""
            text: importExport.fileName
            color: palette.windowText
            font.pixelSize: 12
        }
    }

    ColumnLayout {
        visible: importExport.stage === "credentials"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: importExport.fileName
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            text: qsTr("Password for the file")
            color: palette.placeholderText
            font.pixelSize: 11
        }
        TextField {
            id: importPassword
            objectName: "importPassword"
            Layout.fillWidth: true
            echoMode: TextInput.Password
            text: importExport.password
            onTextChanged: importExport.password = text
            onAccepted: importExport.requestPreview()
        }
        Label {
            visible: importExport.source === "keepass"
            text: importExport.keyFilePath ? qsTr("Key file: ") + importExport.baseName(importExport.keyFilePath) : qsTr("No key file")
            color: palette.placeholderText
            font.pixelSize: 11
        }
        OverlayButton {
            visible: importExport.source === "keepass"
            objectName: "chooseImportKeyFile"
            text: qsTr("Choose key file…")
            enabled: !importExport.busy
            onClicked: importKeyDialog.open()
        }
        RowLayout {
            OverlayButton {
                objectName: "importPreviewButton"
                text: qsTr("Preview")
                enabled: !importExport.busy && importExport.filePath !== ""
                onClicked: importExport.requestPreview()
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "preview" && !importExport.busy
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: qsTr("Check what will be imported")
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "importPreviewCounts"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.windowText
            font.pixelSize: 12
            text: importExport.preview.total > 0
                ? qsTr("%1 entries: %2 logins, %3 notes, %4 cards, %5 SSH keys, %6 passkeys").arg(importExport.preview.total).arg(importExport.preview.logins).arg(importExport.preview.notes).arg(importExport.preview.cards).arg(importExport.preview.ssh).arg(importExport.preview.passkeys)
                : qsTr("The file holds nothing to import")
        }
        Repeater {
            model: importExport.preview.skipped || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: qsTr("Skipped \"%1\": %2").arg(modelData.title).arg(modelData.reason === "recycle-bin" ? qsTr("in the KeePassXC recycle bin") : modelData.reason === "passkey" ? qsTr("the passkey key could not be converted") : modelData.reason)
            }
        }
        Repeater {
            model: importExport.preview.warnings || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: (modelData.kind === "expired" ? qsTr("Expired") : modelData.kind === "totp" ? qsTr("One-time code kept as a custom field") : modelData.kind === "lost-tags" ? qsTr("Tags are not imported") : modelData.kind === "lost-history" ? qsTr("Earlier versions are not imported") : modelData.kind === "lost-attachments" ? qsTr("Attachments are not imported") : modelData.kind === "lost-icons" ? qsTr("The icon is not imported") : modelData.kind === "lost-favorites" ? qsTr("Favourites are not imported") : modelData.kind === "lost-passkeys" ? qsTr("Only one passkey of this entry is imported") : modelData.kind) + ": " + modelData.title
            }
        }
        RowLayout {
            OverlayButton {
                objectName: "importNextButton"
                text: qsTr("Continue")
                enabled: !importExport.busy && (importExport.preview.total > 0 || (importExport.preview.skipped || []).length > 0)
                onClicked: importExport.continueToPlacement()
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "placement"
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: qsTr("Where should the entries go?")
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        RadioButton {
            objectName: "importPlaceFolders"
            text: qsTr("Keep folders as groups")
            checked: importExport.placement === "folders"
            enabled: !importExport.busy
            onClicked: importExport.placement = "folders"
        }
        RadioButton {
            objectName: "importPlaceGroup"
            text: qsTr("Put everything in one group")
            checked: importExport.placement === "group"
            enabled: !importExport.busy
            onClicked: importExport.placement = "group"
        }
        TextField {
            objectName: "importGroupName"
            Layout.fillWidth: true
            visible: importExport.placement === "group"
            text: importExport.groupName
            onTextChanged: importExport.groupName = text
        }
        RadioButton {
            objectName: "importPlaceNone"
            text: qsTr("No group")
            checked: importExport.placement === "none"
            enabled: !importExport.busy
            onClicked: importExport.placement = "none"
        }
        RowLayout {
            OverlayButton {
                objectName: "importConfirmButton"
                text: qsTr("Import")
                enabled: !importExport.busy
                onClicked: importExport.requestImport()
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "summary"
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: qsTr("Imported")
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "importSummaryText"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.windowText
            font.pixelSize: 12
            text: {
                const parts = []
                if (importExport.report.added > 0) parts.push(importExport.report.added === 1 ? qsTr("1 entry added") : qsTr("%1 entries added").arg(importExport.report.added))
                if (importExport.report.duplicates > 0) parts.push(qsTr("%1 duplicates skipped").arg(importExport.report.duplicates))
                if (importExport.report.renamed > 0) parts.push(qsTr("%1 renamed").arg(importExport.report.renamed))
                if ((importExport.report.skipped || []).length > 0) parts.push(qsTr("%1 skipped").arg(importExport.report.skipped.length))
                return parts.length > 0 ? parts.join(", ") : qsTr("The file holds nothing new")
            }
        }
        Repeater {
            model: importExport.report.skipped || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: qsTr("%1: %2").arg(modelData.title).arg(modelData.reason === "passkey" ? qsTr("the passkey key could not be converted") : modelData.reason)
            }
        }
        OverlayButton {
            objectName: "importDoneButton"
            Layout.fillWidth: true
            text: qsTr("Done")
            onClicked: importExport.reset()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "exportCredentials"
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: qsTr("Export")
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            text: qsTr("Master password")
            color: palette.placeholderText
            font.pixelSize: 11
        }
        TextField {
            objectName: "exportPassword"
            Layout.fillWidth: true
            echoMode: TextInput.Password
            text: importExport.password
            onTextChanged: importExport.password = text
            onAccepted: exportSaveDialog.open()
        }
        RowLayout {
            OverlayButton {
                objectName: "exportChooseButton"
                text: qsTr("Choose file and export…")
                enabled: !importExport.busy && importExport.password.length > 0
                onClicked: exportSaveDialog.open()
            }
        }
    }

    FileDialog {
        id: importFileDialog
        title: importExport.source === "keepass" ? qsTr("KeePassXC file") : qsTr("Import file")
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
        title: qsTr("Export")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "tessera"
        nameFilters: ["Tessera (*.tessera)"]
        selectedFile: currentFolder + "/" + importExport.exportDefaultName()
        onAccepted: importExport.chooseExportFile(importExport.localPath(selectedFile))
    }
}
