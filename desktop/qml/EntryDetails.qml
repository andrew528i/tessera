import QtCore
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts

ColumnLayout {
    id: details
    property var entry: ({})
    property string icon: ""
    property var fields: []
    property var attachments: []
    property string totpCode: ""
    property int totpPeriod: 30
    property int remaining: 30
    property double expiresAt: 0
    property bool rolloverRequested: false
    property bool loading: false
    property bool ready: false
    property bool fieldsLoaded: false
    property int maxFieldsHeight: 360
    property var cardFace: (number, url, tile) => ({ "label": "", "start": "#23262b", "end": "#454b55" })
    property bool cardView: true
    property bool passkeyOpen: false
    property bool passkeyExporting: false
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property bool embedded: false
    readonly property bool isCard: entry.kind === "card" && fieldsLoaded && !!field("card.number")
    readonly property var cardFields: {
        const result = {}
        for (const item of fields) {
            if (item.name.startsWith("card.")) {
                result[item.name] = item
            }
        }
        return result
    }
    readonly property var listedFields: fieldsLoaded
        ? fields.filter(item => !(isCard && cardView && item.name.startsWith("card.")) && (passkeyOpen || !item.passkeyDetail)) : []
    readonly property var regularFields: fieldsLoaded ? listedFields.filter(item => !item.app) : []
    readonly property var appFields: fieldsLoaded ? listedFields.filter(item => !!item.app) : []
    readonly property color dangerColor: theme.danger
    readonly property string totpDisplay: details.totpCode.length === 6 ? details.totpCode.slice(0, 3) + " " + details.totpCode.slice(3) : details.totpCode
    readonly property var kindLabels: ({ "login": qsTr("Login"), "note": qsTr("Note"), "card": qsTr("Card"), "ssh": qsTr("SSH key") })
    spacing: theme.spaceM

    signal editRequested()
    signal openInWindowRequested(string path)
    signal openRequested()
    signal websiteOpenRequested(string url)
    signal closeRequested()
    signal deleteRequested(string path)
    signal copyRequested(string value, string message, double validUntil, bool sensitive)
    signal refreshRequested()
    signal passkeyExportRequested(string path, string password, string file)

    onEntryChanged: {
        cardView = true
        passkeyOpen = false
        passkeyExporting = false
        passkeyPassword.text = ""
        bankCard.back = false
        bankCard.shown = false
        expiresAt = 0
        rolloverRequested = false
    }

    function field(name) {
        return fields.find(item => item.name === name) || null
    }

    readonly property string primaryLabel: {
        const item = primaryField()
        return item ? item.label.toLowerCase() : ""
    }

    function primaryField() {
        return fields.find(item => item.secret) || field("notes")
    }

    function scrollBy(pages) {
        const limit = Math.max(0, fieldsFlick.contentHeight - fieldsFlick.height)
        fieldsFlick.contentY = Math.max(0, Math.min(limit, fieldsFlick.contentY + pages * fieldsFlick.height * 0.8))
    }

    function copyField(item) {
        if (item) {
            copyValue(item.copy || item.value, qsTr("%1 copied for 15 seconds.").arg(item.label), 0, item.secret)
        }
    }

    function copyPrimary() {
        if (fieldsLoaded) {
            copyField(primaryField())
        }
    }

    function copyValue(value, message, validUntil = 0, sensitive = false) {
        if (validUntil > 0 && Date.now() / 1000 >= validUntil) {
            return
        }
        copyRequested(value, message, validUntil, sensitive)
    }

    function copyTotp() {
        updateRemaining()
        if (loading || !totpCode || (expiresAt > 0 && Date.now() / 1000 >= expiresAt)) {
            return
        }
        copyValue(totpCode, qsTr("Code copied for 15 seconds."), expiresAt, true)
    }

    function updateRemaining() {
        if (!entry.hasTotp) {
            remaining = 0
            return
        }
        const now = Date.now() / 1000
        remaining = expiresAt > 0 ? Math.max(0, Math.ceil(expiresAt - now)) : 0
        if (expiresAt > 0 && now >= expiresAt) {
            totpCode = ""
            ready = false
            loading = true
            if (visible && !rolloverRequested) {
                rolloverRequested = true
                refreshRequested()
            }
        }
    }

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceXl

        EntryIcon {
            objectName: "detailsIcon"
            title: details.entry.title || ""
            source: details.icon || details.entry.icon || ""
            size: 42
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: theme.spaceXxs

            Label {
                Layout.fillWidth: true
                text: details.entry.title || qsTr("Untitled")
                elide: Text.ElideRight
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "detailsKind"
                Layout.fillWidth: true
                text: [details.kindLabels[details.entry.kind] || "", details.entry.group || qsTr("General")].filter(part => part).join("  ·  ")
                elide: Text.ElideRight
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
        }
    }

    RowLayout {
        visible: details.isCard
        spacing: theme.spaceS

        OverlayButton {
            objectName: "detailsCardView"
            variant: details.cardView ? "primary" : "quiet"
            Layout.preferredHeight: 26
            compact: true
            text: qsTr("Card")
            onClicked: details.cardView = true
        }
        OverlayButton {
            objectName: "detailsFieldsView"
            variant: details.cardView ? "quiet" : "primary"
            Layout.preferredHeight: 26
            compact: true
            text: qsTr("Fields")
            onClicked: details.cardView = false
        }
    }

    BankCard {
        id: bankCard
        objectName: "detailsCard"
        visible: details.isCard && details.cardView
        Layout.fillWidth: true
        Layout.maximumWidth: 360
        Layout.preferredHeight: Math.round(width / 1.586)
        title: details.entry.title || ""
        fields: details.cardFields
        face: details.isCard ? details.cardFace(details.field("card.number").value, details.entry.url || "", theme.tile(details.entry.title)) : ({ "label": "", "start": "#23262b", "end": "#454b55" })
        onCopyRequested: field => details.copyField(field)
    }

    RowLayout {
        visible: details.isCard && details.cardView
        spacing: theme.spaceS

        OverlayButton {
            objectName: "detailsCardTurn"
            variant: "quiet"
            Layout.preferredHeight: 26
            compact: true
            text: bankCard.back ? qsTr("Front side") : qsTr("Back side")
            onClicked: bankCard.back = !bankCard.back
        }
        OverlayButton {
            objectName: "detailsCopyCvv"
            visible: !!details.cardFields["card.cvv"]
            variant: "quiet"
            Layout.preferredHeight: 26
            compact: true
            text: qsTr("Copy CVV")
            onClicked: details.copyField(details.cardFields["card.cvv"])
        }
        OverlayButton {
            objectName: "detailsCopyPin"
            visible: !!details.cardFields["card.pin"]
            variant: "quiet"
            Layout.preferredHeight: 26
            compact: true
            text: qsTr("Copy PIN")
            onClicked: details.copyField(details.cardFields["card.pin"])
        }
    }

    Rectangle {
        visible: !details.fieldsLoaded || details.listedFields.length > 0 || details.attachments.length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? Math.min(fieldsColumn.implicitHeight, details.maxFieldsHeight) : 0
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: theme.mid

        Flickable {
            id: fieldsFlick
            anchors.fill: parent
            contentHeight: fieldsColumn.implicitHeight
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            ScrollBar.vertical: TesseraScrollBar {
                policy: fieldsFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            }

            ColumnLayout {
                id: fieldsColumn
                width: fieldsFlick.width
                spacing: 0

                Label {
                    visible: !details.fieldsLoaded
                    Layout.margins: theme.spaceXl
                    text: qsTr("Loading…")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }

                Repeater {
                    model: details.regularFields

                    Item {
                        id: row
                        required property var modelData
                        required property int index
                        property bool shown: false
                        objectName: "detailsField:" + modelData.name
                        Layout.fillWidth: true
                        implicitHeight: Math.max(40, line.implicitHeight + 14)

                        Rectangle {
                            visible: row.index > 0
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            height: 1
                            color: theme.mid
                        }

                        RowLayout {
                            id: line
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            anchors.rightMargin: theme.spaceS
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: theme.spaceXs

                            Label {
                                objectName: "detailsFieldLabel:" + row.modelData.name
                                text: row.modelData.label
                                Layout.preferredWidth: 118
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                elide: Text.ElideRight
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                spacing: theme.spaceM

                                EntryIcon {
                                    objectName: "detailsAppIcon:" + row.modelData.name
                                    visible: !!row.modelData.app
                                    title: row.modelData.value
                                    source: row.modelData.icon || ""
                                    size: 26
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceXxs

                                    Label {
                                        objectName: "detailsValue:" + row.modelData.name
                                        Layout.fillWidth: true
                                        Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                        Layout.maximumHeight: implicitHeight
                                        clip: true
                                        text: row.modelData.secret && !row.shown ? row.modelData.masked || "••••••••••" : row.modelData.shown || row.modelData.value
                                        textFormat: Text.PlainText
                                        wrapMode: row.modelData.multiline ? Text.WrapAnywhere : Text.NoWrap
                                        elide: row.modelData.multiline ? Text.ElideNone : Text.ElideRight
                                        color: theme.windowText
                                        font.family: row.modelData.secret || row.modelData.name.startsWith("ssh.") ? "monospace" : Qt.application.font.family
                                        font.pixelSize: theme.fontSmall
                                    }
                                    Label {
                                        objectName: "detailsSecondary:" + row.modelData.name
                                        Layout.fillWidth: true
                                        visible: !!row.modelData.secondary
                                        text: row.modelData.secondary || ""
                                        elide: Text.ElideRight
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontTiny
                                    }
                                }
                            }
                            OverlayButton {
                                objectName: "detailsShowButton:" + row.modelData.name
                                visible: row.modelData.secret
                                variant: "quiet"
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                Layout.preferredWidth: 52
                                Layout.preferredHeight: 28
                                compact: true
                                text: row.shown ? qsTr("Hide") : qsTr("Show")
                                onClicked: row.shown = !row.shown
                            }
                            OverlayButton {
                                objectName: "detailsWebsiteOpenButton:" + row.modelData.name
                                visible: row.modelData.name.startsWith("website:") && /^https?:\/\//i.test(row.modelData.value)
                                variant: "quiet"
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 28
                                iconName: "open"
                                onClicked: details.websiteOpenRequested(row.modelData.value)
                                ToolTip.visible: hovered
                                ToolTip.text: qsTr("Open ") + row.modelData.value
                            }
                            OverlayButton {
                                objectName: "detailsPasskeyMore"
                                visible: row.modelData.name === "passkey"
                                variant: "quiet"
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 52
                                Layout.preferredHeight: 28
                                compact: true
                                text: details.passkeyOpen ? qsTr("Less") : qsTr("More")
                                onClicked: details.passkeyOpen = !details.passkeyOpen
                            }
                            OverlayButton {
                                objectName: "detailsCopyButton:" + row.modelData.name
                                visible: row.modelData.name !== "passkey"
                                variant: "quiet"
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 28
                                iconName: "copy"
                                onClicked: details.copyField(row.modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: qsTr("Copy %1").arg((row.modelData.label || row.modelData.name || "").toLowerCase())
                            }
                        }
                    }
                }

                Rectangle {
                    visible: details.appFields.length > 0 && details.regularFields.length > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.preferredHeight: 1
                    color: theme.mid
                }

                Label {
                    objectName: "detailsAppsLabel"
                    visible: details.appFields.length > 0
                    Layout.leftMargin: theme.spaceXl
                    Layout.topMargin: theme.spaceL
                    Layout.bottomMargin: theme.spaceXs
                    text: qsTr("Apps").toUpperCase()
                    color: theme.placeholderText
                    font.pixelSize: theme.fontTiny
                    font.weight: Font.DemiBold
                    font.letterSpacing: 1
                }

                Repeater {
                    model: details.appFields

                    Item {
                        id: appRow
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: Math.max(40, appLine.implicitHeight + 14)

                        Rectangle {
                            visible: appRow.index > 0
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            height: 1
                            color: theme.mid
                        }

                        RowLayout {
                            id: appLine
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            anchors.rightMargin: theme.spaceXl
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: theme.spaceM

                            EntryIcon {
                                objectName: "detailsAppIcon:" + appRow.modelData.name
                                title: appRow.modelData.value
                                source: appRow.modelData.icon || ""
                                size: 26
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: theme.spaceXxs

                                Label {
                                    objectName: "detailsValue:" + appRow.modelData.name
                                    Layout.fillWidth: true
                                    Layout.maximumHeight: implicitHeight
                                    clip: true
                                    text: appRow.modelData.value
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    color: theme.windowText
                                    font.pixelSize: theme.fontSmall
                                }
                                Label {
                                    objectName: "detailsSecondary:" + appRow.modelData.name
                                    Layout.fillWidth: true
                                    visible: !!appRow.modelData.secondary
                                    text: appRow.modelData.secondary || ""
                                    elide: Text.ElideRight
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontTiny
                                }
                            }
                        }
                    }
                }

                OverlayButton {
                    objectName: "detailsPasskeyExport"
                    visible: details.passkeyOpen && !!details.field("passkey")
                    variant: "quiet"
                    Layout.margins: theme.spaceS
                    Layout.preferredHeight: 28
                    compact: true
                    text: qsTr("Export to a file…")
                    onClicked: {
                        details.passkeyExporting = true
                        passkeyPassword.forceActiveFocus()
                    }
                }

                Repeater {
                    model: details.fieldsLoaded ? details.attachments : []

                    Item {
                        id: file
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: 40

                        Rectangle {
                            visible: details.fields.length > 0 || file.index > 0
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            height: 1
                            color: theme.mid
                        }

                        RowLayout {
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            anchors.rightMargin: theme.spaceS
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: theme.spaceXs

                            Label {
                                text: file.index === 0 ? qsTr("Files") : ""
                                Layout.preferredWidth: 118
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                            Label {
                                objectName: "detailsFile:" + file.modelData.name
                                Layout.fillWidth: true
                                text: file.modelData.name + "  ·  " + file.modelData.size
                                elide: Text.ElideMiddle
                                color: theme.windowText
                                font.pixelSize: theme.fontSmall
                            }
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        objectName: "detailsTotp"
        visible: !!details.entry.hasTotp
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? totpColumn.implicitHeight + 24 : 0
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: theme.mid

        ColumnLayout {
            id: totpColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: theme.spaceXl
            anchors.rightMargin: theme.spaceS
            anchors.topMargin: theme.spaceXl
            spacing: theme.spaceM

            RowLayout {
                Layout.fillWidth: true
                spacing: theme.spaceM
                Label {
                    text: qsTr("One-time code")
                    Layout.preferredWidth: 118
                    Layout.alignment: Qt.AlignVCenter
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                Label {
                    objectName: "detailsTotpCode"
                    text: details.loading ? "······" : details.totpDisplay
                    Layout.alignment: Qt.AlignVCenter
                    color: theme.highlight
                    font.family: "monospace"
                    font.pixelSize: theme.fontHeadline
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.alignment: Qt.AlignVCenter
                    text: qsTr("%1 s").arg(details.remaining)
                    color: theme.placeholderText
                    font.pixelSize: theme.fontTiny
                }
                Item { Layout.fillWidth: true }
                OverlayButton {
                    objectName: "detailsTotpCopyButton"
                    variant: "quiet"
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 28
                    iconName: "copy"
                    enabled: !details.loading && details.totpCode.length > 0
                    onClicked: details.copyTotp()
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("Copy code")
                }
            }

        }
    }

    ColumnLayout {
        objectName: "passkeyExportPanel"
        visible: details.passkeyExporting
        Layout.fillWidth: true
        spacing: theme.spaceM

        Label {
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            text: qsTr("The file holds the passkey itself. Anyone who gets it can sign in as you, so import it into the other password manager right away and then delete the file.")
            wrapMode: Text.WordWrap
            color: theme.windowText
            font.pixelSize: theme.fontCaption
        }
        TesseraTextField {
            id: passkeyPassword
            objectName: "passkeyExportPassword"
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            echoMode: TextInput.Password
            placeholderText: qsTr("Master password")
            enabled: throttleSeconds === 0
            onAccepted: if (text && throttleSeconds === 0) passkeyFile.open()
        }
        Label {
            objectName: "passkeyExportThrottle"
            visible: details.throttleSeconds > 0
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            wrapMode: Text.WordWrap
            text: details.throttleMessage
            color: theme.danger
            font.pixelSize: theme.fontCaption
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            OverlayButton {
                objectName: "passkeyExportCancel"
                text: qsTr("Cancel")
                onClicked: {
                    passkeyPassword.text = ""
                    details.passkeyExporting = false
                }
            }
            OverlayButton {
                objectName: "passkeyExportConfirm"
                variant: "primary"
                enabled: passkeyPassword.text.length > 0 && throttleSeconds === 0
                text: qsTr("Export…")
                onClicked: passkeyFile.open()
            }
        }
    }

    FileDialog {
        id: passkeyFile
        fileMode: FileDialog.SaveFile
        defaultSuffix: "passkey"
        nameFilters: ["Passkey files (*.passkey)"]
        currentFolder: StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        selectedFile: currentFolder + "/" + (details.entry.title || "passkey").replace(/[^\p{L}\p{N} ._-]/gu, "_") + ".passkey"
        onAccepted: details.finishPasskeyExport(selectedFile)
    }

    function finishPasskeyExport(file) {
        if (throttleSeconds > 0) return
        passkeyExportRequested(entry.path, passkeyPassword.text, decodeURIComponent(file.toString().replace(/^file:\/\//, "")))
        passkeyPassword.text = ""
        passkeyExporting = false
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.topMargin: 0
        spacing: theme.spaceS

        OverlayButton {
            objectName: "detailsBackButton"
            visible: !details.embedded
            iconName: "back"
            Layout.preferredWidth: 40
            onClicked: details.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Back")
        }
        OverlayButton { objectName: "detailsEditButton"; text: qsTr("Edit"); enabled: details.fieldsLoaded; onClicked: details.editRequested() }
        OverlayButton { objectName: "detailsOpenWindowButton"; visible: !details.embedded; text: qsTr("Open in window"); enabled: details.fieldsLoaded; onClicked: details.openInWindowRequested(details.entry.path) }
        Item { Layout.fillWidth: true; Layout.minimumWidth: 0 }
        OverlayButton {
            objectName: "detailsDeleteButton"
            variant: "danger"
            text: qsTr("Move to trash")
            onClicked: details.deleteRequested(details.entry.path)
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: details.visible && !!details.entry.hasTotp
        onTriggered: details.updateRemaining()
    }
}
