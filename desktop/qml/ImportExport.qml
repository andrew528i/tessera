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
            onClicked: importExport.closeRequested()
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
            text: qsTr("Export to a Tessera backup…")
            enabled: !importExport.busy
            onClicked: importExport.startExport("tessera")
        }
        OverlayButton {
            objectName: "exportXmlButton"
            Layout.fillWidth: true
            text: qsTr("Export to KeePass XML…")
            enabled: !importExport.busy
            onClicked: importExport.startExport("xml")
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Tessera backups open with the master password. KeePass XML is an open file KeePassXC can import; attachments, earlier versions, tags and icons stay behind.")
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
            text: importExport.source === "keepass" ? qsTr("Pick a KeePassXC export or database") : qsTr("Pick a Tessera backup file")
            color: palette.windowText
            font.pixelSize: 13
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
                objectName: "importCredentialsBack"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.stage = "pick"
            }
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
                text: (modelData.kind === "expired" ? qsTr("Expired") : modelData.kind === "totp" ? qsTr("One-time code kept as a custom field") : modelData.kind === "lost-tags" ? qsTr("Tags are not imported") : modelData.kind === "lost-history" ? qsTr("Earlier versions are not imported") : modelData.kind === "lost-attachments" ? qsTr("Attachments are not imported") : modelData.kind === "lost-icons" ? qsTr("The icon is not imported") : modelData.kind) + ": " + modelData.title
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
                objectName: "importPlacementBack"
                text: "←"
                Layout.preferredWidth: 40
                enabled: !importExport.busy
                onClicked: importExport.stage = "preview"
            }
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
            text: importExport.exportFormat === "tessera" ? qsTr("Export to a Tessera backup") : qsTr("Export to KeePass XML")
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
                text: qsTr("Continue")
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
            text: importExport.losses.length > 0 ? qsTr("Not everything will be exported") : qsTr("Everything fits this format")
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
                    ? (modelData.count === 1 ? qsTr("1 attachment will not be exported") : qsTr("%1 attachments will not be exported").arg(modelData.count))
                    : (modelData.count === 1 ? qsTr("1 entry's earlier versions will not be exported") : qsTr("%1 entries' earlier versions will not be exported").arg(modelData.count))
            }
        }
        RowLayout {
            OverlayButton {
                objectName: "exportCancelButton"
                text: qsTr("Cancel")
                enabled: !importExport.busy
                onClicked: importExport.reset()
            }
            OverlayButton {
                objectName: "exportChooseButton"
                text: importExport.losses.length > 0 ? qsTr("Export anyway…") : qsTr("Choose file and export…")
                enabled: !importExport.busy
                onClicked: exportSaveDialog.open()
            }
        }
    }

    FileDialog {
        id: importFileDialog
        title: importExport.source === "keepass" ? qsTr("KeePassXC file") : qsTr("Tessera backup")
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
        defaultSuffix: importExport.exportFormat === "tessera" ? "tessera" : "xml"
        nameFilters: importExport.exportFormat === "tessera" ? ["Tessera backup (*.tessera)"] : ["KeePass XML (*.xml)"]
        onAccepted: importExport.chooseExportFile(importExport.localPath(selectedFile))
    }
}
