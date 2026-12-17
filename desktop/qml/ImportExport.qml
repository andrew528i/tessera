import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

ColumnLayout {
    id: importExport
    property bool busy: false
    property string stage: "home"
    property string source: ""
    property string exportFormat: ""
    property string filePath: ""
    property string fileName: ""
    property string keyFilePath: ""
    property string password: ""
    property string exportPath: ""
    property string groupName: "KeePassXC"
    property string placement: "group"
    property var preview: ({})
    property var report: ({})
    property var losses: []
    spacing: 8

    signal closeRequested()
    signal previewRequested(string path, string password, string keyFile)
    signal importRequested(string path, string password, string keyFile, string placement, string group)
    signal exportPreviewRequested(string format, string password)
    signal exportRequested(string format, string password, string path)

    TesseraPalette { id: palette }

    function back() {
        if (stage === "home") {
            closeRequested()
        } else if (stage === "source" || stage === "summary" || stage === "exportCredentials") {
            reset()
        } else if (stage === "pick") {
            stage = "source"
        } else if (stage === "credentials") {
            stage = "pick"
        } else if (stage === "preview") {
            stage = "credentials"
        } else if (stage === "placement") {
            stage = "preview"
        } else if (stage === "exportLosses") {
            stage = "exportCredentials"
        }
    }

    function reset() {
        stage = "home"
        source = ""
        exportFormat = ""
        filePath = ""
        fileName = ""
        keyFilePath = ""
        password = ""
        exportPath = ""
        groupName = "KeePassXC"
        placement = "group"
        preview = ({})
        report = ({})
        losses = []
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
        placement = kind === "keepass" ? "group" : "folders"
        groupName = kind === "keepass" ? "KeePassXC" : ""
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

    function startExport(kind) {
        exportFormat = kind
        password = ""
        exportPath = ""
        losses = []
        stage = "exportCredentials"
    }

    function requestExportPreview() {
        if (!busy && exportFormat && password.length > 0) {
            exportPreviewRequested(exportFormat, password)
        }
    }

    function setExportLosses(items) {
        losses = items
        stage = "exportLosses"
    }

    function chooseExportFile(path) {
        if (!busy && exportFormat && exportPath === "") {
            exportPath = path
            exportRequested(exportFormat, password, path)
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
            text: "Import and export"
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
            onClicked: importExport.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: "Back"
        }
    }

    ColumnLayout {
        visible: importExport.stage === "home"
        Layout.fillWidth: true
        spacing: 8
        OverlayButton {
            objectName: "importButton"
            Layout.fillWidth: true
            text: "Import from a file…"
            enabled: !importExport.busy
            onClicked: importExport.stage = "source"
        }
        OverlayButton {
            objectName: "exportTesseraButton"
            Layout.fillWidth: true
            text: "Export to a Tessera backup…"
            enabled: !importExport.busy
            onClicked: importExport.startExport("tessera")
        }
        OverlayButton {
            objectName: "exportXmlButton"
            Layout.fillWidth: true
            text: "Export to KeePass XML…"
            enabled: !importExport.busy
            onClicked: importExport.startExport("xml")
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: "Tessera backups open with the master password. KeePass XML is an open file KeePassXC can import; attachments, earlier versions, tags and icons stay behind."
            color: palette.placeholderText
            font.pixelSize: 11
        }
    }

    ColumnLayout {
        visible: importExport.stage === "source"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: "Where do your passwords come from?"
            color: palette.windowText
            font.pixelSize: 13
        }
        OverlayButton {
            objectName: "importSourceTessera"
            Layout.fillWidth: true
            text: "Tessera backup"
            enabled: !importExport.busy
            onClicked: importExport.startImport("tessera")
        }
        OverlayButton {
            objectName: "importSourceKeepass"
            Layout.fillWidth: true
            text: "KeePassXC"
            enabled: !importExport.busy
            onClicked: importExport.startImport("keepass")
        }
        OverlayButton {
            objectName: "importSourceBack"
            text: "←"
            Layout.preferredWidth: 40
            onClicked: importExport.reset()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "pick"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: importExport.source === "keepass" ? "Pick a KeePassXC export or database" : "Pick a Tessera backup file"
            color: palette.windowText
            font.pixelSize: 13
        }
        OverlayButton {
            objectName: "chooseImportFile"
            Layout.fillWidth: true
            text: importExport.fileName ? "Choose another file…" : "Choose file…"
            enabled: !importExport.busy
            onClicked: importFileDialog.open()
        }
        Label {
            visible: importExport.fileName !== ""
            text: importExport.fileName
            color: palette.windowText
            font.pixelSize: 12
        }
        RowLayout {
            OverlayButton {
                objectName: "importSourceChangeBack"
                text: "←"
                Layout.preferredWidth: 40
                onClicked: importExport.reset()
            }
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
            text: "Password for the file"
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
            text: importExport.keyFilePath ? "Key file: " + importExport.baseName(importExport.keyFilePath) : "No key file"
            color: palette.placeholderText
            font.pixelSize: 11
        }
        OverlayButton {
            visible: importExport.source === "keepass"
            objectName: "chooseImportKeyFile"
            text: "Choose key file…"
            enabled: !importExport.busy
            onClicked: importKeyDialog.open()
        }
        RowLayout {
            OverlayButton {
                objectName: "importCredentialsBack"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.stage = "pick"
            }
            OverlayButton {
                objectName: "importPreviewButton"
                text: "Preview"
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
            text: "Check what will be imported"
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
                ? importExport.preview.total + " entries: " + importExport.preview.logins + " logins, " + importExport.preview.notes + " notes, "
                    + importExport.preview.cards + " cards, " + importExport.preview.ssh + " SSH keys, " + importExport.preview.passkeys + " passkeys"
                : "The file holds nothing to import"
        }
        Repeater {
            model: importExport.preview.skipped || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: "Skipped \"" + modelData.title + "\": " + (modelData.reason === "recycle-bin" ? "in the KeePassXC recycle bin" : modelData.reason === "passkey" ? "the passkey key could not be converted" : modelData.reason)
            }
        }
        Repeater {
            model: importExport.preview.warnings || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: (modelData.kind === "expired" ? "Expired" : modelData.kind === "totp" ? "One-time code kept as a custom field" : modelData.kind === "lost-tags" ? "Tags are not imported" : modelData.kind === "lost-history" ? "Earlier versions are not imported" : modelData.kind === "lost-attachments" ? "Attachments are not imported" : modelData.kind === "lost-icons" ? "The icon is not imported" : modelData.kind) + ": " + modelData.title
            }
        }
        RowLayout {
            OverlayButton {
                objectName: "importPreviewBack"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.stage = "credentials"
            }
            OverlayButton {
                objectName: "importNextButton"
                text: "Continue"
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
            text: "Where should the entries go?"
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        RadioButton {
            objectName: "importPlaceFolders"
            text: "Keep folders as groups"
            checked: importExport.placement === "folders"
            enabled: !importExport.busy
            onClicked: importExport.placement = "folders"
        }
        RadioButton {
            objectName: "importPlaceGroup"
            text: "Put everything in one group"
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
            text: "No group"
            checked: importExport.placement === "none"
            enabled: !importExport.busy
            onClicked: importExport.placement = "none"
        }
        RowLayout {
            OverlayButton {
                objectName: "importPlacementBack"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.stage = "preview"
            }
            OverlayButton {
                objectName: "importConfirmButton"
                text: "Import"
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
            text: "Imported"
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
                if (importExport.report.added > 0) parts.push(importExport.report.added + (importExport.report.added === 1 ? " entry added" : " entries added"))
                if (importExport.report.duplicates > 0) parts.push(importExport.report.duplicates + " duplicates skipped")
                if (importExport.report.renamed > 0) parts.push(importExport.report.renamed + " renamed")
                if ((importExport.report.skipped || []).length > 0) parts.push(importExport.report.skipped.length + " skipped")
                return parts.length > 0 ? parts.join(", ") : "The file holds nothing new"
            }
        }
        Repeater {
            model: importExport.report.skipped || []
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: modelData.title + ": " + (modelData.reason === "passkey" ? "the passkey key could not be converted" : modelData.reason)
            }
        }
        OverlayButton {
            objectName: "importDoneButton"
            Layout.fillWidth: true
            text: "Done"
            onClicked: importExport.reset()
        }
    }

    ColumnLayout {
        visible: importExport.stage === "exportCredentials"
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: importExport.exportFormat === "tessera" ? "Export to a Tessera backup" : "Export to KeePass XML"
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Label {
            text: "Master password"
            color: palette.placeholderText
            font.pixelSize: 11
        }
        TextField {
            objectName: "exportPassword"
            Layout.fillWidth: true
            echoMode: TextInput.Password
            text: importExport.password
            onTextChanged: importExport.password = text
            onAccepted: importExport.requestExportPreview()
        }
        RowLayout {
            OverlayButton {
                objectName: "exportBackButton"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.reset()
            }
            OverlayButton {
                objectName: "exportPreviewButton"
                text: "Continue"
                enabled: !importExport.busy && importExport.password.length > 0
                onClicked: importExport.requestExportPreview()
            }
        }
    }

    ColumnLayout {
        visible: importExport.stage === "exportLosses"
        Layout.fillWidth: true
        spacing: 6
        Label {
            text: importExport.losses.length > 0 ? "Not everything will be exported" : "Everything fits this format"
            color: palette.windowText
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Repeater {
            model: importExport.losses
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                font.pixelSize: 11
                text: modelData.kind === "attachments"
                    ? (modelData.count === 1 ? "1 attachment" : modelData.count + " attachments") + " will not be exported"
                    : (modelData.count === 1 ? "1 entry's earlier versions" : modelData.count + " entries' earlier versions") + " will not be exported"
            }
        }
        RowLayout {
            OverlayButton {
                objectName: "exportCancelButton"
                text: "Cancel"
                enabled: !importExport.busy
                onClicked: importExport.reset()
            }
            OverlayButton {
                objectName: "exportChooseButton"
                text: importExport.losses.length > 0 ? "Export anyway…" : "Choose file and export…"
                enabled: !importExport.busy
                onClicked: exportSaveDialog.open()
            }
        }
    }

    FileDialog {
        id: importFileDialog
        title: importExport.source === "keepass" ? "KeePassXC file" : "Tessera backup"
        fileMode: FileDialog.OpenFile
        onAccepted: importExport.pickFile(importExport.localPath(selectedFile))
    }

    FileDialog {
        id: importKeyDialog
        title: "Key file"
        fileMode: FileDialog.OpenFile
        onAccepted: importExport.pickKeyFile(importExport.localPath(selectedFile))
    }

    FileDialog {
        id: exportSaveDialog
        title: "Export"
        fileMode: FileDialog.SaveFile
        defaultSuffix: importExport.exportFormat === "tessera" ? "tessera" : "xml"
        nameFilters: importExport.exportFormat === "tessera" ? ["Tessera backup (*.tessera)"] : ["KeePass XML (*.xml)"]
        onAccepted: importExport.chooseExportFile(importExport.localPath(selectedFile))
    }
}
