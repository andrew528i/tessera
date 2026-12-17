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
    property string placement: "group"
    property var preview: ({})
    property var report: ({})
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
        placement = "group"
        preview = ({})
        report = ({})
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

    function localPath(url) {
        const text = url.toString()
        return decodeURIComponent(text.replace(/^file:\/\//, ""))
    }

    function baseName(path) {
        const parts = path.split("/")
        return parts[parts.length - 1]
    }

    function startImport(kind) {
        source = kind
        filePath = ""
        fileName = ""
        keyFilePath = ""
        password = ""
        preview = ({})
        report = ({})
        groupName = importExport.sourceDefaultGroup(kind)
        placement = groupName.length > 0 ? "group" : "folders"
        stage = "pick"
    }

    function pickFile(path) {
        filePath = path
        fileName = baseName(path)
        keyFilePath = ""
        password = ""
        stage = "credentials"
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

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: qsTr("Import and export")
            color: palette.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "importExportBack"
            text: "←"
            Layout.preferredWidth: 40
            enabled: !importExport.busy
            onClicked: importExport.back()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
        }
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
            text: qsTr("Tessera backup")
            enabled: !importExport.busy
            onClicked: importExport.startImport("tessera")
        }
        OverlayButton {
            objectName: "importSourceKeepass"
            Layout.fillWidth: true
            text: qsTr("KeePassXC")
            enabled: !importExport.busy
            onClicked: importExport.startImport("keepass")
        }
        OverlayButton {
            objectName: "importSourceOnepassword"
            Layout.fillWidth: true
            text: qsTr("1Password")
            enabled: !importExport.busy
            onClicked: importExport.startImport("onepassword")
        }
        OverlayButton {
            objectName: "importSourceBitwarden"
            Layout.fillWidth: true
            text: qsTr("Bitwarden")
            enabled: !importExport.busy
            onClicked: importExport.startImport("bitwarden")
        }
    }

    ColumnLayout {
        visible: importExport.stage === "pick"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: importExport.source === "keepass" ? qsTr("Pick a KeePassXC export or database")
                : importExport.source === "onepassword" ? qsTr("Pick a 1Password export")
                : importExport.source === "bitwarden" ? qsTr("Pick a Bitwarden export")
                : qsTr("Pick a Tessera backup file")
            color: palette.windowText
            font.pixelSize: 13
        }
        OverlayButton {
            objectName: "chooseImportFile"
            Layout.fillWidth: true
            variant: importExport.onboarding ? "primary" : "normal"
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
            Layout.fillWidth: importExport.onboarding
            text: qsTr("Choose key file…")
            enabled: !importExport.busy
            onClicked: importKeyDialog.open()
        }
        OverlayButton {
            objectName: "importPreviewButton"
            Layout.fillWidth: importExport.onboarding
            variant: importExport.onboarding ? "primary" : "normal"
            text: qsTr("Preview")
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
        OverlayButton {
            objectName: "importNextButton"
            Layout.fillWidth: importExport.onboarding
            variant: importExport.onboarding ? "primary" : "normal"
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
            variant: importExport.onboarding ? "primary" : "normal"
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
