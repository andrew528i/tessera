import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

ColumnLayout {
    id: importExport
    property bool busy: false
    property bool onboarding: false
    property int columnWidth: 420
    property string stage: "home"
    property string source: ""
    property string filePath: ""
    property string fileName: ""
    property string keyFilePath: ""
    property string password: ""
    property string exportPath: ""
    property string groupName: "KeePassXC"
    property string placement: "folders"
    property string issueTitle: ""
    property string issueLine: ""
    property string summaryText: ""
    property string groupsText: ""
    property string healthCounts: ""
    property string previewCountsText: ""
    property var previewAlreadyRows: []
    property var previewRecycleRows: []
    property bool alreadyExpanded: false
    property bool recycleExpanded: false
    property var issueSteps: []
    property bool issueHow: false
    property bool keyHint: false
    property var preview: ({})
    property var report: ({})
    spacing: 8

    signal closeRequested()
    signal previewRequested(string path, string password, string keyFile)
    signal importRequested(string path, string password, string keyFile, string placement, string group)
    signal exportRequested(string password, string path)
    signal healthRequested()
    signal notify(string message)

    TesseraPalette { id: palette }

    component IssueBlock: ColumnLayout {
        id: issueRoot
        property string prefix: "import"
        property string titleText: ""
        property string lineText: ""
        property var steps: []
        property bool expanded: false
        signal toggled()
        Layout.fillWidth: true
        spacing: 6
        Label {
            objectName: issueRoot.prefix + "IssueTitle"
            visible: text.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: issueRoot.titleText
            color: palette.windowText
            font.pixelSize: 14
            font.weight: Font.DemiBold
        }
        Label {
            objectName: issueRoot.prefix + "Error"
            visible: text.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: issueRoot.lineText
            color: palette.placeholderText
            font.pixelSize: 12
        }
        OverlayButton {
            objectName: issueRoot.prefix + "How"
            visible: (issueRoot.steps || []).length > 0
            variant: "quiet"
            flush: true
            fontSize: 12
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
                color: palette.placeholderText
                font.pixelSize: 12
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
        spacing: 2
        Item {
            Layout.fillWidth: true
            implicitHeight: differenceLabel.implicitHeight
            Label {
                id: differenceLabel
                objectName: differenceRoot.prefix
                text: (differenceRoot.open ? "▾ " : "▸ ") + differenceRoot.caption + " · " + differenceRoot.rows.length
                color: palette.placeholderText
                font.pixelSize: 12
            }
            MouseArea {
                anchors.fill: parent
                onClicked: differenceRoot.toggled()
            }
        }
        Repeater {
            model: differenceRoot.open ? differenceRoot.rows : []
            Label {
                required property var modelData
                Layout.fillWidth: true
                Layout.leftMargin: 14
                wrapMode: Text.WordWrap
                text: modelData.title
                color: palette.placeholderText
                font.pixelSize: 11
            }
        }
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
        if (stage === "home") {
            closeRequested()
        } else if (stage === "source" || stage === "summary" || stage === "exportCredentials") {
            if (importExport.onboarding) {
                finishOnboarding()
            } else {
                reset()
            }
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
        onboarding = false
        source = ""
        filePath = ""
        fileName = ""
        keyFilePath = ""
        password = ""
        exportPath = ""
        groupName = "KeePassXC"
        placement = "folders"
        preview = ({})
        report = ({})
        summaryText = ""
        groupsText = ""
        healthCounts = ""
        previewCountsText = ""
        previewAlreadyRows = []
        previewRecycleRows = []
        alreadyExpanded = false
        recycleExpanded = false
        keyHint = false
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

    function sourceDefaultGroup(kind) {
        if (kind === "keepass") return "KeePassXC"
        if (kind === "onepassword") return "1Password"
        if (kind === "bitwarden") return "Bitwarden"
        return ""
    }

    function sourceIcon(kind) {
        const name = kind === "keepass" ? "keepassxc"
            : kind === "onepassword" || kind === "1password" ? "onepassword"
            : kind === "bitwarden" ? "bitwarden"
            : kind === "keepassxc" ? "keepassxc"
            : "tessera"
        return Qt.resolvedUrl("icons/" + name + ".png")
    }

    function localPath(url) {
        const text = url.toString()
        return decodeURIComponent(text.replace(/^file:\/\//, ""))
    }

    function baseName(path) {
        const parts = path.split("/")
        return parts[parts.length - 1]
    }

    function restrictedSteps() {
        return [
            qsTr("Open Bitwarden → Tools → Export vault"),
            qsTr("Choose File format: JSON and “Password protected”"),
            qsTr("Enter a file password and export")
        ]
    }

    function openFailed(message, kind) {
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
            if (source === "keepass" && keyFilePath === "") {
                showIssue("", qsTr("Wrong password, or this file also needs a key file"), [])
                keyHint = true
            } else {
                showIssue(qsTr("Wrong password"), qsTr("Enter the password this file was made with."), [])
                keyHint = false
            }
            stage = "credentials"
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

    function startImport(kind) {
        source = kind
        filePath = ""
        fileName = ""
        keyFilePath = ""
        password = ""
        preview = ({})
        report = ({})
        clearIssue()
        keyHint = false
        groupName = importExport.sourceDefaultGroup(kind)
        placement = "folders"
        stage = "pick"
    }

    function pickFile(path) {
        filePath = path
        fileName = baseName(path)
        keyFilePath = ""
        password = ""
        keyHint = false
        clearIssue()
        stage = "credentials"
    }

    function pickKeyFile(path) {
        keyFilePath = path
        keyHint = false
        clearIssue()
    }

    function removeKeyFile() {
        keyFilePath = ""
        keyHint = false
        clearIssue()
    }

    function requestPreview() {
        if (busy || !filePath) return
        if (source === "tessera" && password.length === 0) {
            showIssue("", qsTr("Enter the password the backup was made with"), [])
            return
        }
        clearIssue()
        keyHint = false
        previewRequested(filePath, password, keyFilePath)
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

    function setPreview(value) {
        if (!value || !(value.total > 0)) {
            showIssue(qsTr("Nothing to import"), qsTr("This file has no entries. Export it again from the app that made it."), [])
            preview = ({})
            previewCountsText = ""
            previewAlreadyRows = []
            previewRecycleRows = []
            keyHint = false
            stage = "pick"
            return
        }
        clearIssue()
        preview = value
        const rows = value.rows || []
        previewCountsText = previewCounts(value)
        previewAlreadyRows = rows.filter(row => !row.in_recycle_bin && row.status && row.status.kind === "copy")
        previewRecycleRows = rows.filter(row => row.in_recycle_bin)
        alreadyExpanded = false
        recycleExpanded = false
        stage = "preview"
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
        clearIssue()
        stage = "exportCredentials"
    }

    function openFile(path) {
        reset()
        source = "tessera"
        filePath = path
        fileName = baseName(path)
        stage = "credentials"
    }

    function skipReasonText(reason) {
        return reason === "recycle-bin" ? qsTr("in the KeePassXC recycle bin") : reason === "passkey" ? qsTr("the passkey key could not be converted") : reason === "too-large" ? qsTr("too large") : reason
    }

    function warningReasonText(kind) {
        return kind === "expired" ? qsTr("Expired") : kind === "totp" ? qsTr("One-time code kept as a custom field") : kind === "lost-tags" ? qsTr("Tags are not imported") : kind === "lost-history" ? qsTr("Earlier versions are not imported") : kind === "lost-attachments" ? qsTr("Attachments are not imported") : kind === "lost-icons" ? qsTr("The icon is not imported") : kind === "lost-favorites" ? qsTr("Favourites are not imported") : kind === "lost-passkeys" ? qsTr("Only one passkey of this entry is imported") : kind === "too-large" ? qsTr("too large") : kind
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

    focus: true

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
            Accessible.name: qsTr("Back")
        }
        Label {
            objectName: "importExportTitle"
            text: importExport.stage === "home"
                ? qsTr("Import and export")
                : importExport.stage === "exportCredentials"
                    ? qsTranslate("ImportTitle", "Export")
                    : qsTranslate("ImportTitle", "Import")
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
        OverlayButton {
            objectName: "importSourceTessera"
            Layout.fillWidth: true
            icon.source: importExport.sourceIcon("tessera")
            iconSize: 22
            text: qsTr("Tessera backup")
            enabled: !importExport.busy
            onClicked: importExport.startImport("tessera")
        }
        OverlayButton {
            objectName: "importSourceKeepass"
            Layout.fillWidth: true
            icon.source: importExport.sourceIcon("keepass")
            iconSize: 22
            text: qsTr("KeePassXC")
            enabled: !importExport.busy
            onClicked: importExport.startImport("keepass")
        }
        OverlayButton {
            objectName: "importSourceOnepassword"
            Layout.fillWidth: true
            icon.source: importExport.sourceIcon("onepassword")
            iconSize: 22
            text: qsTr("1Password")
            enabled: !importExport.busy
            onClicked: importExport.startImport("onepassword")
        }
        OverlayButton {
            objectName: "importSourceBitwarden"
            Layout.fillWidth: true
            icon.source: importExport.sourceIcon("bitwarden")
            iconSize: 22
            text: qsTr("Bitwarden")
            enabled: !importExport.busy
            onClicked: importExport.startImport("bitwarden")
        }
    }

    ColumnLayout {
        visible: importExport.stage === "pick"
        Layout.fillWidth: true
        spacing: 10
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
        RowLayout {
            visible: importExport.issueTitle.length === 0 && importExport.issueLine.length === 0
            spacing: 10
            Image {
                objectName: "importPickIcon"
                source: importExport.sourceIcon(importExport.source)
                sourceSize.width: 24
                sourceSize.height: 24
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
                fillMode: Image.PreserveAspectFit
                smooth: true
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: importExport.source === "keepass" ? qsTr("Pick a KeePassXC export or database")
                    : importExport.source === "onepassword" ? qsTr("Pick a 1Password export")
                    : importExport.source === "bitwarden" ? qsTr("Pick a Bitwarden export")
                    : qsTr("Pick a Tessera backup file")
                color: palette.windowText
                font.pixelSize: 13
            }
        }
        RowLayout {
            visible: importExport.fileName !== "" && importExport.issueTitle.length === 0 && importExport.issueLine.length === 0
            spacing: 10
            Image {
                source: importExport.sourceIcon(importExport.source)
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
                color: palette.windowText
                font.pixelSize: 13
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
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Image {
                objectName: "importFileNameIcon"
                source: importExport.sourceIcon(importExport.source)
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
                color: palette.windowText
                font.pixelSize: 13
                font.weight: Font.DemiBold
            }
        }
        Label {
            objectName: "importPasswordLabel"
            text: qsTr("Password for the file")
            color: palette.placeholderText
            font.pixelSize: 11
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            radius: 7
            color: palette.base
            border.width: 1
            border.color: importPassword.activeFocus ? palette.highlight : palette.mid
            TextInput {
                id: importPassword
                objectName: "importPassword"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                color: palette.windowText
                selectionColor: palette.highlight
                selectedTextColor: palette.highlightedText
                font.pixelSize: 13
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
            spacing: 10
            Label {
                objectName: "importKeyFileName"
                Layout.fillWidth: true
                elide: Text.ElideMiddle
                text: qsTr("Key file: %1").arg(importExport.baseName(importExport.keyFilePath))
                color: palette.placeholderText
                font.pixelSize: 11
            }
            OverlayButton {
                objectName: "removeImportKeyFile"
                variant: "quiet"
                flush: true
                fontSize: 12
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
            fontSize: 12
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
            text: importExport.previewCountsText.length > 0 ? importExport.previewCountsText : qsTr("The file holds nothing to import")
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
                color: palette.placeholderText
                font.pixelSize: 11
                text: qsTr("“%1”: %2").arg(modelData.title).arg(modelData.reason)
            }
        }
        OverlayButton {
            objectName: "importNextButton"
            variant: importExport.onboarding ? "primary" : "normal"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Continue")
            enabled: !importExport.busy && (importExport.preview.total > 0 || (importExport.preview.skipped || []).length > 0)
            onClicked: importExport.continueToPlacement()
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
        spacing: 6
        Label {
            objectName: "importSummaryText"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.windowText
            font.pixelSize: 14
            font.weight: Font.DemiBold
            text: importExport.summaryText
        }
        Label {
            objectName: "importGroupsText"
            visible: importExport.groupsText.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            font.pixelSize: 12
            text: importExport.groupsText
        }
        RowLayout {
            visible: importExport.healthCounts.length > 0
            Layout.fillWidth: true
            spacing: 8
            Label {
                objectName: "importHealthCounts"
                Layout.alignment: Qt.AlignVCenter
                color: palette.placeholderText
                font.pixelSize: 12
                text: importExport.healthCounts
            }
            OverlayButton {
                objectName: "openHealth"
                variant: "quiet"
                flush: true
                fontSize: 12
                Layout.alignment: Qt.AlignVCenter
                text: qsTr("Review")
                onClicked: importExport.healthRequested()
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
        OverlayButton {
            objectName: "exportChooseButton"
            Layout.alignment: Qt.AlignLeft
            Layout.fillWidth: false
            text: qsTr("Choose file and export…")
            enabled: !importExport.busy && importExport.password.length > 0
            onClicked: exportSaveDialog.open()
        }
    }

    FileDialog {
        id: importFileDialog
        title: importExport.source === "keepass" ? qsTr("KeePassXC file")
            : importExport.source === "onepassword" ? qsTr("1Password export")
            : importExport.source === "bitwarden" ? qsTr("Bitwarden export")
            : qsTr("Tessera backup")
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
