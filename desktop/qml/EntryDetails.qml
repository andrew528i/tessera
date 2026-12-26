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
    property string awaitedCode: ""
    property int totpPeriod: 30
    property double now: Date.now() / 1000
    readonly property int remaining: !!entry.hasTotp && expiresAt > 0 ? Math.max(0, Math.ceil(expiresAt - now)) : 0
    readonly property bool totpExpired: expiresAt > 0 && now >= expiresAt
    property int clipboardSeconds: 15
    property double expiresAt: 0
    property bool rolloverRequested: false
    property bool loading: false
    property bool holdsHeight: false
    property bool ready: false
    property bool fieldsLoaded: false
    property int maxFieldsHeight: 360
    property var shortcuts: ({})
    property var cardFace: (number, url, tile) => ({ "label": "", "start": "#23262b", "end": "#454b55" })
    property var wifiNetwork: (title, username) => ""
    property var wifiCode: (network, password) => ""
    property var renderMarkdown: (text, link, code) => ({ "blocks": [], "links": [], "head": "", "plain": text, "tooLarge": false })
    readonly property bool cardView: cardPages.currentIndex === 0
    property string passkeyOpen: ""
    property string passkeyAction: ""
    readonly property bool passkeyExporting: passkeyAction === "export"
    property string passkeySecret: ""
    property int throttleSeconds: 0
    property string throttleMessage: ""
    property bool embedded: false
    property string loadError: ""
    property string editedText: ""
    property bool taskSaving: false
    property string copiedKey: ""
    onFieldsChanged: taskSaving = false
    readonly property bool isCard: entry.kind === "card" && fieldsLoaded && !!field("card.number")
    readonly property var cardFields: {
        const result = {}
        for (const item of fields) {
            if (item.name.startsWith("card.") && !item.name.startsWith("card.billing.")) {
                result[item.name] = item
            }
        }
        return result
    }
    readonly property var listedFields: fieldsLoaded
        ? fields.filter(item => !item.name.startsWith("card.billing.") && !(isCard && item.name.startsWith("card."))) : []
    readonly property var cardDetailFields: isCard ? fields.filter(item => item.name.startsWith("card.") && !item.name.startsWith("card.billing.")) : []
    readonly property var regularFields: fieldsLoaded ? listedFields.filter(item => !item.app) : []
    readonly property var appFields: fieldsLoaded ? listedFields.filter(item => !!item.app) : []
    readonly property var formattedNote: fieldsLoaded ? fields.find(item => item.name === "notes" && !!item.markdown && (item.value || "").trim().length > 0) || null : null
    readonly property var mainFields: regularFields.filter(item => !item.name.startsWith("website:") && !item.name.startsWith("custom.") && item !== formattedNote)
    readonly property var billingFields: fieldsLoaded ? fields.filter(item => item.name.startsWith("card.billing.")) : []
    readonly property var websiteFields: regularFields.filter(item => item.name.startsWith("website:"))
    readonly property var customFields: regularFields.filter(item => item.name.startsWith("custom."))
    readonly property var tags: (entry.tags || "").split(",").filter(tag => theme.tagOrder.indexOf(tag) >= 0)
    readonly property string network: fieldsLoaded && tags.indexOf("wifi") >= 0 ? wifiNetwork(entry.title || "", field("username") ? field("username").value : "") : ""
    readonly property color dangerColor: theme.danger
    readonly property string totpDisplay: details.totpCode.length === 6 ? details.totpCode.slice(0, 3) + " " + details.totpCode.slice(3) : details.totpCode
    readonly property bool totpShown: !loading && totpCode.length > 0 && !totpExpired
    readonly property var kindLabels: ({ "login": qsTr("Login"), "note": qsTr("Note"), "card": qsTr("Card"), "ssh": qsTr("SSH key") })
    readonly property string kindLabel: tags.indexOf("wifi") >= 0 ? qsTr("Wi-Fi") : kindLabels[entry.kind] || ""
    property real maxDialogHeight: 0
    readonly property real dialogHeight: shareNetworkDialog.visible ? shareNetworkDialog.implicitHeight : 0
    property bool pageActive: true
    spacing: theme.spaceXxl

    signal editRequested()
    signal openInWindowRequested(string path)
    signal openRequested()
    signal websiteOpenRequested(string url)
    signal closeRequested()
    signal deleteRequested(string path)
    signal copyRequested(string value, string message, double validUntil, bool sensitive)
    signal refreshRequested()
    signal retryRequested()
    signal historyRequested()
    signal passkeyExportRequested(string path, string credential, string password, string file)
    signal passkeyNameRequested(string path, string credential, string label)
    signal passkeyRemoveRequested(string path, string credential, string site)
    signal taskMarkRequested(string path, string revision, int line, bool done, string label)

    Keys.onLeftPressed: event => {
        event.accepted = isCard
        if (isCard) {
            showCardPage(0)
        }
    }
    Keys.onRightPressed: event => {
        event.accepted = isCard
        if (isCard) {
            showCardPage(1)
        }
    }
    onVisibleChanged: if (!visible) {
        shareNetworkDialog.close()
        awaitedCode = ""
    }
    onTotpShownChanged: Qt.callLater(copyAwaitedCode)
    onFieldsLoadedChanged: if (!fieldsLoaded) conceal()

    Connections {
        target: details.Window.window
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            if (!details.Window.window.visible) {
                shareNetworkDialog.close()
            }
        }
    }

    readonly property string entryPath: entry.path || ""
    onEntryChanged: {
        rolloverRequested = false
        now = Date.now() / 1000
    }
    onEntryPathChanged: conceal()
    function conceal() {
        cardPages.sideways = 0
        cardPages.instant = true
        cardPages.currentIndex = 0
        cardPages.instant = false
        passkeyOpen = ""
        passkeyAction = ""
        passkeySecret = ""
        bankCard.back = false
        bankCard.numberShown = false
        bankCard.backShown = false
        markdownNote.shown = false
        shareNetworkDialog.close()
    }
    onExpiresAtChanged: {
        rolloverRequested = false
        now = Date.now() / 1000
    }

    function field(name) {
        return fields.find(item => item.name === name) || null
    }

    function openPasskey() {
        return fields.find(item => item.passkeyRow && item.credential === passkeyOpen) || null
    }

    function showRow(row) {
        const bottom = row.mapToItem(body, 0, 0).y + row.height + theme.spaceS
        const limit = Math.max(0, fieldsFlick.contentHeight - fieldsFlick.height)
        if (bottom > fieldsFlick.contentY + fieldsFlick.height) {
            fieldsFlick.contentY = Math.min(limit, bottom - fieldsFlick.height)
        }
    }

    readonly property string primaryLabel: {
        const item = primaryField()
        return item ? item.label.toLowerCase() : ""
    }

    function primaryField() {
        return fields.find(item => item.secret) || field("notes")
    }

    function showCardPage(index) {
        const tabFocused = cardTab.activeFocus || fieldsTab.activeFocus
        cardPages.currentIndex = index
        if (tabFocused) {
            (index === 0 ? cardTab : fieldsTab).forceActiveFocus()
        }
    }

    function shareNetwork() {
        const password = field("password")
        shareNetworkDialog.network = network
        shareNetworkDialog.code = wifiCode(network, password ? password.value : "")
        shareNetworkDialog.open()
    }

    function scrollCardPages(event) {
        const now = Date.now()
        if (now - cardPages.lastWheel > 400) {
            cardPages.sideways = 0
        }
        cardPages.lastWheel = now
        const across = event.pixelDelta.x !== 0 ? event.pixelDelta.x : event.angleDelta.x / 2
        const down = event.pixelDelta.y !== 0 ? event.pixelDelta.y : event.angleDelta.y / 2
        if (Math.abs(across) <= Math.abs(down)) {
            cardPages.sideways = 0
            return
        }
        cardPages.sideways += across
        if (Math.abs(cardPages.sideways) >= theme.spaceHuge) {
            showCardPage(cardPages.sideways < 0 ? 1 : 0)
            cardPages.sideways = 0
        }
    }

    function scrollBy(pages) {
        const limit = Math.max(0, fieldsFlick.contentHeight - fieldsFlick.height)
        fieldsFlick.contentY = Math.max(0, Math.min(limit, fieldsFlick.contentY + pages * fieldsFlick.height * 0.8))
    }

    function copyField(item) {
        if (item) {
            const message = item.secret ? qsTr("%1 copied. The clipboard clears in %n seconds.", "", details.clipboardSeconds).arg(item.label) : qsTr("%1 copied").arg(item.label)
            copyValue(item.copy || item.value, message, 0, item.secret)
        }
    }

    function copyAndMark(name, copy) {
        const key = (entry.path || "") + "\n" + name
        if (copy() !== false) {
            copiedKey = key
            copiedTimer.restart()
        }
    }

    function copyPrimary() {
        if (fieldsLoaded) {
            const item = primaryField()
            copyField(item && item === formattedNote ? Object.assign({}, item, { "value": markdownNote.document.plain }) : item)
        }
    }

    function copyValue(value, message, validUntil = 0, sensitive = false) {
        if (validUntil > 0 && Date.now() / 1000 >= validUntil) {
            return
        }
        copyRequested(value, message, validUntil, sensitive)
    }

    function copyAwaitedCode() {
        const path = awaitedCode
        if (totpShown && path) {
            awaitedCode = ""
            if (path === entry.path) {
                copyAndMark("totp", copyTotp)
            }
        }
    }

    function copyTotp() {
        updateRemaining()
        if (loading || !totpCode || (expiresAt > 0 && Date.now() / 1000 >= expiresAt)) {
            awaitedCode = entry.path || ""
            return false
        }
        copyValue(totpCode, qsTr("Code copied. The clipboard clears in %n seconds.", "", details.clipboardSeconds), expiresAt, true)
        return true
    }

    function updateRemaining() {
        now = Date.now() / 1000
        if (!!entry.hasTotp && totpExpired && visible && !rolloverRequested) {
            rolloverRequested = true
            refreshRequested()
        }
    }

    function websiteHost(url) {
        return url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "").split(/[/?#]/)[0] || url
    }

    TesseraPalette { id: theme }

    Timer {
        id: copiedTimer
        interval: 1500
        onTriggered: details.copiedKey = ""
    }

    component Panel: Rectangle {
        default property alias content: panelColumn.data
        Layout.fillWidth: true
        implicitHeight: panelColumn.implicitHeight
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: theme.mid

        ColumnLayout {
            id: panelColumn
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: 0
        }
    }

    component SectionLabel: Label {
        Layout.leftMargin: theme.spaceXs
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
        font.weight: Font.DemiBold
        font.letterSpacing: 0.6
        font.capitalization: Font.AllUppercase
    }

    component IconAction: OverlayButton {
        variant: "quiet"
        Layout.alignment: Qt.AlignVCenter
        Layout.preferredWidth: theme.controlHeight
        Layout.preferredHeight: theme.controlHeight
    }

    component FieldRow: Reveal {
        id: row
        required property var modelData
        required property int index
        open: !modelData.passkeyDetail || keyOpen
        fitItem: false
        readonly property bool actions: !!modelData.passkeyActions
        readonly property bool keyOpen: !!modelData.credential && details.passkeyOpen === modelData.credential
        property string label: modelData.label
        property bool shown: false
        readonly property bool website: modelData.name.startsWith("website:")
        readonly property bool app: !!modelData.app
        readonly property string valueText: modelData.secret && !shown ? modelData.masked || "••••••••••" : modelData.shown || modelData.value
        objectName: "detailsField:" + modelData.name
        fullHeight: actions ? actionsBox.implicitHeight + 2 * theme.spaceM : Math.max(details.embedded ? 56 : 40, line.implicitHeight + (details.embedded ? 2 * theme.spaceXl : 14))
        onMovingChanged: if (actions && open && !moving) details.showRow(row)
        onFullHeightChanged: if (actions && open && !moving) Qt.callLater(details.showRow, row)

        Rectangle {
            objectName: row.keyOpen ? "detailsPasskeyTint:" + row.modelData.name : ""
            visible: row.keyOpen
            anchors.fill: parent
            color: theme.midlight
        }

        Rectangle {
            visible: row.index > 0
            anchors.left: parent.left
            anchors.leftMargin: theme.spaceXl
            anchors.right: parent.right
            height: 1
            color: theme.mid
        }

        ColumnLayout {
            id: actionsBox
            visible: row.actions
            anchors.left: parent.left
            anchors.leftMargin: theme.spaceXl
            anchors.right: parent.right
            anchors.rightMargin: theme.spaceXl
            anchors.verticalCenter: parent.verticalCenter
            spacing: theme.spaceM

            RowLayout {
                visible: details.passkeyAction === ""
                spacing: theme.spaceXxl
                OverlayButton {
                    objectName: row.keyOpen ? "detailsPasskeyName" : ""
                    variant: "quiet"
                    compact: true
                    flush: true
                    text: qsTr("Name…")
                    onClicked: {
                        nameField.text = row.modelData.passkeyLabel || ""
                        details.passkeyAction = "name"
                        nameField.forceActiveFocus()
                    }
                }
                OverlayButton {
                    objectName: row.keyOpen ? "detailsPasskeyExport" : ""
                    variant: "quiet"
                    compact: true
                    flush: true
                    text: qsTr("Export to a file…")
                    onClicked: {
                        details.passkeyAction = "export"
                        exportField.forceActiveFocus()
                    }
                }
                OverlayButton {
                    objectName: row.keyOpen ? "detailsPasskeyRemove" : ""
                    variant: "dangerQuiet"
                    compact: true
                    flush: true
                    text: qsTr("Remove…")
                    onClicked: details.passkeyAction = "remove"
                }
                Item { Layout.fillWidth: true }
            }

            ColumnLayout {
                objectName: row.keyOpen ? "passkeyNamePanel" : ""
                visible: details.passkeyAction === "name"
                Layout.fillWidth: true
                spacing: theme.spaceM

                Label {
                    Layout.fillWidth: true
                    text: qsTr("Optional. A name such as Laptop or 2FA tells keys apart and shows wherever Tessera offers this passkey.")
                    wrapMode: Text.WordWrap
                    color: theme.windowText
                    font.pixelSize: theme.fontCaption
                }
                TesseraTextField {
                    id: nameField
                    objectName: row.keyOpen ? "passkeyNameField" : ""
                    Layout.fillWidth: true
                    placeholderText: qsTr("Name")
                    onAccepted: details.finishPasskeyName(text)
                }
                RowLayout {
                    Layout.fillWidth: true
                    Item { Layout.fillWidth: true }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyNameCancel" : ""
                        text: qsTr("Cancel")
                        onClicked: details.passkeyAction = ""
                    }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyNameSave" : ""
                        variant: "primary"
                        enabled: nameField.text.trim() !== (row.modelData.passkeyLabel || "").trim()
                        text: qsTr("Save")
                        onClicked: details.finishPasskeyName(nameField.text)
                    }
                }
            }

            ColumnLayout {
                objectName: row.keyOpen ? "passkeyRemovePanel" : ""
                visible: details.passkeyAction === "remove"
                Layout.fillWidth: true
                spacing: theme.spaceS

                Label {
                    objectName: row.keyOpen ? "passkeyRemoveQuestion" : ""
                    Layout.fillWidth: true
                    text: row.modelData.passkeyLabel ? qsTr("Remove %1?").arg(row.modelData.passkeyLabel) : qsTr("Remove the passkey added on %1?").arg(row.modelData.added || "")
                    wrapMode: Text.WordWrap
                    color: theme.windowText
                    font.pixelSize: theme.fontSmall
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("Signing in to %1 with this passkey stops working. History keeps a copy. Remove it on the site too.").arg(row.modelData.site || "")
                    wrapMode: Text.WordWrap
                    color: theme.windowText
                    font.pixelSize: theme.fontCaption
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: theme.spaceXs
                    Item { Layout.fillWidth: true }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyRemoveCancel" : ""
                        text: qsTr("Cancel")
                        onClicked: details.passkeyAction = ""
                    }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyRemoveConfirm" : ""
                        variant: "danger"
                        text: qsTr("Remove")
                        onClicked: details.finishPasskeyRemoval()
                    }
                }
            }

            ColumnLayout {
                objectName: row.keyOpen ? "passkeyExportPanel" : ""
                visible: details.passkeyAction === "export"
                Layout.fillWidth: true
                spacing: theme.spaceM

                Label {
                    Layout.fillWidth: true
                    text: qsTr("The file holds the passkey itself. Anyone who gets it can sign in as you, so import it into the other password manager right away and then delete the file.")
                    wrapMode: Text.WordWrap
                    color: theme.windowText
                    font.pixelSize: theme.fontCaption
                }
                TesseraTextField {
                    id: exportField
                    objectName: row.keyOpen ? "passkeyExportPassword" : ""
                    Layout.fillWidth: true
                    echoMode: TextInput.Password
                    placeholderText: qsTr("Master password")
                    enabled: details.throttleSeconds === 0
                    onTextChanged: if (row.keyOpen) details.passkeySecret = text
                    onVisibleChanged: if (!visible) text = ""
                    onAccepted: if (text && details.throttleSeconds === 0) passkeyFile.open()
                }
                Label {
                    objectName: row.keyOpen ? "passkeyExportThrottle" : ""
                    visible: details.throttleSeconds > 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: details.throttleMessage
                    color: theme.danger
                    font.pixelSize: theme.fontCaption
                }
                RowLayout {
                    Layout.fillWidth: true
                    Item { Layout.fillWidth: true }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyExportCancel" : ""
                        text: qsTr("Cancel")
                        onClicked: details.passkeyAction = ""
                    }
                    OverlayButton {
                        objectName: row.keyOpen ? "passkeyExportConfirm" : ""
                        variant: "primary"
                        enabled: exportField.text.length > 0 && details.throttleSeconds === 0
                        text: qsTr("Export…")
                        onClicked: passkeyFile.open()
                    }
                }
            }
        }

        RowLayout {
            id: line
            visible: !row.actions
            anchors.left: parent.left
            anchors.leftMargin: theme.spaceXl
            anchors.right: parent.right
            anchors.rightMargin: theme.spaceS
            anchors.verticalCenter: parent.verticalCenter
            spacing: theme.spaceXs

            Label {
                objectName: details.embedded || row.app ? "" : "detailsFieldLabel:" + row.modelData.name
                visible: !details.embedded && !row.app
                text: row.label
                Layout.preferredWidth: 118
                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                elide: Text.ElideRight
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            EntryIcon {
                objectName: "detailsAppIcon:" + row.modelData.name
                visible: row.app
                Layout.rightMargin: theme.spaceS
                title: row.modelData.value
                source: row.modelData.icon || ""
                size: 28
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                spacing: theme.spaceXxs

                Label {
                    objectName: details.embedded && !row.app ? "detailsFieldLabel:" + row.modelData.name : ""
                    visible: details.embedded && !row.app
                    Layout.fillWidth: true
                    text: row.website ? details.websiteHost(row.modelData.value) : row.label
                    elide: Text.ElideRight
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                Label {
                    objectName: "detailsValue:" + row.modelData.name
                    Layout.fillWidth: true
                    text: row.valueText
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    maximumLineCount: row.modelData.multiline || row.modelData.secret ? 1000000 : 4
                    elide: row.modelData.multiline || row.modelData.secret ? Text.ElideNone : Text.ElideRight
                    color: theme.windowText
                    font.family: row.modelData.secret || row.modelData.name.startsWith("ssh.") ? "monospace" : Qt.application.font.family
                    font.pixelSize: details.embedded ? theme.fontBody : theme.fontSmall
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
            IconAction {
                objectName: row.modelData.secret ? "detailsShowButton:" + row.modelData.name : ""
                visible: row.modelData.secret
                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                iconName: row.shown ? "eyeOff" : "eye"
                onClicked: row.shown = !row.shown
                hint: row.shown ? qsTr("Hide %1").arg(row.label) : qsTr("Show %1").arg(row.label)
            }
            IconAction {
                readonly property bool usable: row.website && !row.app && /^https?:\/\//i.test(row.modelData.value)
                objectName: usable ? "detailsWebsiteOpenButton:" + row.modelData.name : ""
                visible: usable
                iconName: "open"
                onClicked: details.websiteOpenRequested(row.modelData.value)
                hint: qsTr("Open %1").arg(row.modelData.value)
            }
            OverlayButton {
                readonly property bool opened: details.passkeyOpen === row.modelData.credential
                objectName: row.modelData.passkeyRow ? "detailsPasskeyMore" + row.modelData.name.slice(7) : ""
                visible: !!row.modelData.passkeyRow
                variant: "quiet"
                Layout.alignment: Qt.AlignVCenter
                compact: true
                iconName: opened ? "chevronDown" : "chevronRight"
                text: opened ? qsTr("Less") : qsTr("More")
                onClicked: {
                    details.passkeyOpen = opened ? "" : row.modelData.credential
                    details.passkeyAction = ""
                }
            }
            IconAction {
                id: copyAction
                objectName: !row.modelData.passkeyRow && !row.modelData.noCopy && !row.app ? "detailsCopyButton:" + row.modelData.name : ""
                visible: !row.modelData.passkeyRow && !row.modelData.noCopy && !row.app
                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                iconName: "copy"
                confirmed: details.copiedKey === (details.entry.path || "") + "\n" + row.modelData.name
                onClicked: details.copyAndMark(row.modelData.name, () => details.copyField(row.modelData))
                hint: copyAction.confirmed ? qsTr("%1 copied").arg(row.label) : qsTr("Copy %1").arg(row.label)
                shortcut: row.modelData === details.primaryField() ? details.shortcuts.copy || "" : ""
            }
        }
    }

    RowLayout {
        objectName: "detailsHeader"
        Layout.fillWidth: true
        spacing: theme.spaceXl

        EntryIcon {
            id: headerIcon
            objectName: "detailsIcon"
            Layout.alignment: Qt.AlignTop
            title: details.entry.title || ""
            source: details.icon || details.entry.icon || ""
            size: details.embedded ? 52 : 42
        }
        ColumnLayout {
            id: headerText
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: Math.max(0, Math.round((headerIcon.size - headerTitle.implicitHeight - headerKind.implicitHeight - spacing) / 2))
            spacing: theme.spaceXxs

            Label {
                id: headerTitle
                objectName: "detailsTitle"
                Layout.fillWidth: true
                text: details.entry.title || qsTr("Untitled")
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                maximumLineCount: details.embedded ? 8 : 1
                elide: Text.ElideRight
                color: theme.windowText
                font.pixelSize: details.embedded && details.width >= 320 ? theme.fontHeadline : theme.fontTitle
                font.weight: Font.DemiBold
            }
            Label {
                id: headerKind
                objectName: "detailsKind"
                Layout.fillWidth: true
                text: [details.kindLabel, details.entry.group || qsTr("General")].filter(part => part).join("  ·  ")
                elide: Text.ElideRight
                color: theme.placeholderText
                font.pixelSize: details.embedded ? theme.fontBody : theme.fontCaption
            }
            Flow {
                objectName: "detailsTags"
                visible: details.embedded && details.tags.length > 0
                Layout.fillWidth: true
                Layout.topMargin: theme.spaceXs
                spacing: theme.spaceS

                Repeater {
                    model: details.tags

                    Rectangle {
                        id: tagChip
                        required property string modelData
                        readonly property color tint: theme.tagTint(modelData)
                        objectName: "detailsTag:" + modelData
                        width: tagText.implicitWidth + 2 * theme.spaceM
                        height: tagText.implicitHeight + theme.spaceXs
                        radius: theme.radiusS
                        color: Qt.rgba(tint.r, tint.g, tint.b, 0.12)
                        border.width: 1
                        border.color: Qt.rgba(tint.r, tint.g, tint.b, 0.24)

                        Label {
                            id: tagText
                            anchors.centerIn: parent
                            text: theme.tagLabel(tagChip.modelData)
                            color: tagChip.tint
                            font.pixelSize: theme.fontCaption
                            font.weight: Font.Medium
                        }
                    }
                }
            }
        }
        OverlayButton {
            objectName: "detailsEditButton"
            visible: true
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: Math.max(0, Math.round(headerText.Layout.topMargin + headerTitle.implicitHeight / 2 - implicitHeight / 2))
            variant: "quiet"
            iconName: "edit"
            text: qsTr("Edit")
            shortcut: details.shortcuts.edit || ""
            enabled: details.fieldsLoaded
            onClicked: details.editRequested()
        }
    }

    RowLayout {
        objectName: "detailsCardTabs"
        visible: details.isCard
        spacing: theme.spaceM
        Keys.onLeftPressed: details.showCardPage(0)
        Keys.onRightPressed: details.showCardPage(1)

        Pill {
            id: cardTab
            objectName: "detailsCardView"
            text: qsTr("Card")
            selected: details.cardView
            toggleable: true
            Accessible.role: Accessible.RadioButton
            Accessible.onToggleAction: details.showCardPage(0)
            onClicked: details.showCardPage(0)
        }
        Pill {
            id: fieldsTab
            objectName: "detailsFieldsView"
            text: qsTr("Details")
            selected: !details.cardView
            toggleable: true
            Accessible.role: Accessible.RadioButton
            Accessible.onToggleAction: details.showCardPage(1)
            onClicked: details.showCardPage(1)
        }
    }

    Item {
        id: cardPages
        objectName: "detailsCardPages"
        property int currentIndex: 0
        property real sideways: 0
        property double lastWheel: 0
        property bool instant: false
        property real dragged: 0
        readonly property real step: width + theme.spaceXxl
        readonly property real offset: step > 0 ? -pagesRow.x / step : 0
        readonly property bool moving: pageDrag.active || slide.running
        visible: details.isCard
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(cardPage.implicitHeight, cardFieldsPage.implicitHeight)
        clip: true
        DragHandler {
            id: pageDrag
            target: null
            yAxis.enabled: false
            onActiveTranslationChanged: if (active) cardPages.dragged = activeTranslation.x
            onActiveChanged: {
                if (!active && Math.abs(cardPages.dragged) > cardPages.width / 4) {
                    details.showCardPage(cardPages.dragged < 0 ? 1 : 0)
                }
                cardPages.dragged = 0
            }
        }
        WheelHandler {
            orientation: Qt.Horizontal
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            onWheel: event => details.scrollCardPages(event)
        }

        Item {
            id: pagesRow
            x: -cardPages.currentIndex * cardPages.step + Math.max(-cardPages.step, Math.min(cardPages.step, cardPages.dragged))
            width: cardPages.width + cardPages.step
            height: cardPages.height
            Behavior on x {
                enabled: !pageDrag.active && !cardPages.instant && !theme.reducedMotion
                NumberAnimation { id: slide; duration: theme.motionStandard; easing.type: Easing.OutCubic }
            }

            ColumnLayout {
                id: cardPage
                visible: cardPages.offset < 0.999
                width: cardPages.width
                spacing: theme.spaceM

                BankCard {
                    id: bankCard
                    objectName: "detailsCard"
                    Layout.fillWidth: true
                    Layout.maximumWidth: 360
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredHeight: Math.round(width / 1.586)
                    title: details.entry.title || ""
                    fields: details.cardFields
                    face: details.isCard ? details.cardFace(details.field("card.number").value, details.entry.url || "", theme.tile(details.entry.title)) : ({ "label": "", "start": "#23262b", "end": "#454b55" })
                    onCopyRequested: field => details.copyField(field)
                }
                Flow {
                    Layout.fillWidth: true
                    Layout.maximumWidth: bankCard.Layout.maximumWidth
                    Layout.alignment: Qt.AlignHCenter
                    spacing: theme.spaceM

                    Pill {
                        objectName: "detailsCardTurn"
                        text: bankCard.back ? qsTr("Front side") : qsTr("Back side")
                        onClicked: bankCard.back = !bankCard.back
                    }
                    Pill {
                        objectName: "detailsCopyCvv"
                        visible: !!details.cardFields["card.cvv"]
                        iconName: "copy"
                        text: qsTr("Copy CVV")
                        confirmed: details.copiedKey === (details.entry.path || "") + "\n" + "card.cvv"
                        onClicked: details.copyAndMark("card.cvv", () => details.copyField(details.cardFields["card.cvv"]))
                    }
                    Pill {
                        objectName: "detailsCopyPin"
                        visible: !!details.cardFields["card.pin"]
                        iconName: "copy"
                        text: qsTr("Copy PIN")
                        confirmed: details.copiedKey === (details.entry.path || "") + "\n" + "card.pin"
                        onClicked: details.copyAndMark("card.pin", () => details.copyField(details.cardFields["card.pin"]))
                    }
                }
                Label {
                    visible: details.embedded
                    Layout.fillWidth: true
                    Layout.maximumWidth: bankCard.Layout.maximumWidth
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("Click a value on the card to copy it, or the card itself to turn it over.")
                    wrapMode: Text.WordWrap
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
            }

            Item {
                id: cardFieldsPage
                visible: cardPages.offset > 0.001
                x: cardPages.step
                width: cardPages.width
                implicitHeight: cardFieldsPanel.implicitHeight

                Panel {
                    id: cardFieldsPanel
                    objectName: "detailsCardFields"
                    width: parent.width

                    Repeater {
                        model: details.cardDetailFields
                        FieldRow {}
                    }
                }
            }
        }
    }

    ScrollRoom { id: fieldsRoom; flick: fieldsFlick }

    Flickable {
        id: fieldsFlick
        objectName: "detailsBody"
        Layout.fillWidth: true
        Layout.fillHeight: details.embedded || details.holdsHeight
        Layout.preferredHeight: details.embedded ? -1 : Math.min(body.implicitHeight, details.maxFieldsHeight)
        contentHeight: body.implicitHeight
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: TesseraScrollBar {
            policy: fieldsFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        }

        ColumnLayout {
            id: body
            width: fieldsFlick.width - fieldsRoom.space
            spacing: theme.spaceXxl

            Label {
                objectName: "detailsNothingSaved"
                visible: details.fieldsLoaded && details.fields.length === 0 && details.attachments.length === 0 && !details.entry.hasTotp
                Layout.fillWidth: true
                Layout.leftMargin: theme.spaceXs
                text: qsTr("Nothing else is saved in this entry yet.")
                wrapMode: Text.WordWrap
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }

            Panel {
                visible: !details.fieldsLoaded || details.mainFields.length > 0 || !!details.entry.hasTotp

                Label {
                    visible: !details.fieldsLoaded && details.loadError.length === 0
                    Layout.margins: theme.spaceXl
                    text: qsTr("Loading…")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                ColumnLayout {
                    visible: !details.fieldsLoaded && details.loadError.length > 0
                    Layout.margins: theme.spaceXl
                    spacing: theme.spaceS

                    Label {
                        objectName: "detailsLoadError"
                        Layout.fillWidth: true
                        text: details.loadError
                        wrapMode: Text.WordWrap
                        color: theme.danger
                        font.pixelSize: theme.fontCaption
                    }
                    OverlayButton {
                        objectName: "detailsPanelRetryButton"
                        compact: true
                        text: qsTr("Try again")
                        onClicked: details.retryRequested()
                    }
                }

                Repeater {
                    model: details.mainFields
                    FieldRow {}
                }

                Item {
                    objectName: "detailsTotp"
                    visible: !!details.entry.hasTotp
                    Layout.fillWidth: true
                    implicitHeight: totpLine.implicitHeight + 2 * theme.spaceXl

                    Rectangle {
                        visible: details.mainFields.length > 0 || !details.fieldsLoaded
                        anchors.left: parent.left
                        anchors.leftMargin: theme.spaceXl
                        anchors.right: parent.right
                        height: 1
                        color: theme.mid
                    }

                    RowLayout {
                        id: totpLine
                        anchors.left: parent.left
                        anchors.leftMargin: theme.spaceXl
                        anchors.right: parent.right
                        anchors.rightMargin: theme.spaceS
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: theme.spaceM

                        Label {
                            visible: !details.embedded
                            text: qsTr("One-time code")
                            Layout.preferredWidth: 118 - theme.spaceXs
                            color: theme.placeholderText
                            font.pixelSize: theme.fontCaption
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs

                            Label {
                                visible: details.embedded
                                text: qsTr("One-time code")
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                            Label {
                                objectName: "detailsTotpCode"
                                Layout.fillWidth: true
                                text: details.totpShown ? details.totpDisplay : "··· ···"
                                Accessible.name: details.totpShown ? details.totpDisplay : qsTr("Refreshing the code")
                                color: details.totpShown ? theme.windowText : theme.placeholderText
                                font.family: "monospace"
                                font.pixelSize: theme.fontHeadline
                                font.weight: Font.DemiBold
                            }
                        }
                        TotpBadge {
                            objectName: "detailsTotpCountdown"
                            visible: details.totpShown
                            remaining: details.remaining
                            period: details.totpPeriod
                        }
                        IconAction {
                            id: totpCopyAction
                            objectName: "detailsTotpCopyButton"
                            iconName: "copy"
                            confirmed: details.copiedKey === (details.entry.path || "") + "\n" + "totp"
                            onClicked: details.copyAndMark("totp", () => details.copyTotp())
                            hint: totpCopyAction.confirmed ? qsTr("%1 copied").arg(qsTr("One-time code")) : qsTr("Copy %1").arg(qsTr("One-time code"))
                            shortcut: details.shortcuts.copyTotp || ""
                        }
                    }
                }
            }

            ColumnLayout {
                objectName: "detailsBilling"
                visible: details.billingFields.length > 0
                Layout.fillWidth: true
                spacing: theme.spaceS

                SectionLabel { text: qsTr("Billing address") }
                Panel {
                    Repeater {
                        model: details.billingFields
                        FieldRow {}
                    }
                }
            }

            MarkdownNote {
                id: markdownNote
                visible: !!details.formattedNote
                label: details.formattedNote ? details.formattedNote.label : ""
                source: details.formattedNote ? details.formattedNote.value : ""
                secret: !!details.formattedNote && details.formattedNote.secret
                embedded: details.embedded
                renderMarkdown: details.renderMarkdown
                interactive: !!details.formattedNote && !!details.formattedNote.revision && !details.taskSaving
                onCopyRequested: (value, label) => details.copyField({ "label": label, "value": value, "secret": secret })
                onLinkRequested: link => markdownLink.show(link)
                onTaskToggled: (line, done, text) => {
                    details.taskSaving = true
                    taskSavingTimer.restart()
                    details.taskMarkRequested(details.entry.path, details.formattedNote.revision, line, done, text)
                }
            }

            OverlayButton {
                objectName: "detailsShareNetwork"
                visible: details.network.length > 0
                variant: "quiet"
                compact: true
                iconName: "qr"
                text: qsTr("Share network")
                onClicked: details.shareNetwork()
            }

            ColumnLayout {
                visible: details.websiteFields.length > 0
                Layout.fillWidth: true
                spacing: theme.spaceS

                SectionLabel { text: qsTr("Websites") }
                Panel {
                    Repeater {
                        model: details.websiteFields
                        FieldRow {}
                    }
                }
            }

            ColumnLayout {
                visible: details.appFields.length > 0
                Layout.fillWidth: true
                spacing: theme.spaceS

                SectionLabel { objectName: "detailsAppsLabel"; text: qsTr("Apps") }
                Panel {
                    Repeater {
                        model: details.appFields
                        FieldRow {}
                    }
                }
            }

            ColumnLayout {
                visible: details.customFields.length > 0
                Layout.fillWidth: true
                spacing: theme.spaceS

                SectionLabel { text: qsTr("More") }
                Panel {
                    Repeater {
                        model: details.customFields
                        FieldRow {}
                    }
                }
            }

            ColumnLayout {
                visible: details.fieldsLoaded && details.attachments.length > 0
                Layout.fillWidth: true
                spacing: theme.spaceS

                SectionLabel { text: qsTr("Files") }
                Panel {
                    Repeater {
                        model: details.fieldsLoaded ? details.attachments : []

                        Item {
                            id: file
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            implicitHeight: 44

                            Rectangle {
                                visible: file.index > 0
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceXl
                                anchors.right: parent.right
                                height: 1
                                color: theme.mid
                            }
                            Label {
                                objectName: "detailsFile:" + file.modelData.name
                                anchors.left: parent.left
                                anchors.leftMargin: theme.spaceXl
                                anchors.right: parent.right
                                anchors.rightMargin: theme.spaceXl
                                anchors.verticalCenter: parent.verticalCenter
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

    RowLayout {
        objectName: "detailsFooter"
        visible: details.embedded && details.fieldsLoaded
        Layout.fillWidth: true
        Layout.leftMargin: theme.spaceXs
        spacing: theme.spaceM

        Label {
            objectName: "detailsEdited"
            visible: details.editedText.length > 0
            text: details.editedText
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "historyTab"
            variant: "quiet"
            compact: true
            iconName: "history"
            text: qsTr("History")
            onClicked: details.historyRequested()
        }
    }

    Timer {
        id: taskSavingTimer
        interval: 5000
        onTriggered: details.taskSaving = false
    }

    ShareNetworkDialog {
        id: shareNetworkDialog
        maxHeight: details.maxDialogHeight
    }

    MarkdownLinkDialog {
        id: markdownLink
        objectName: "detailsLinkDialog"
        onOpenRequested: target => details.websiteOpenRequested(target)
        onCopyRequested: target => details.copyField({ "label": qsTr("Link"), "value": target, "secret": markdownNote.secret })
    }

    FileDialog {
        id: passkeyFile
        fileMode: FileDialog.SaveFile
        defaultSuffix: "passkey"
        nameFilters: [qsTr("Passkey files (%1)").arg("*.passkey")]
        currentFolder: StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        selectedFile: currentFolder + "/" + (details.entry.title || "passkey").replace(/[^\p{L}\p{N} ._-]/gu, "_") + ".passkey"
        onAccepted: details.finishPasskeyExport(selectedFile)
    }

    function finishPasskeyName(text) {
        const kept = openPasskey()
        if (!kept || text.trim() === (kept.passkeyLabel || "").trim()) return
        passkeyNameRequested(entry.path, kept.credential, text.trim())
        passkeyAction = ""
    }

    function finishPasskeyRemoval() {
        const kept = openPasskey()
        if (kept) passkeyRemoveRequested(entry.path, kept.credential, kept.site)
        passkeyAction = ""
        passkeyOpen = ""
    }

    function finishPasskeyExport(file) {
        if (throttleSeconds > 0) return
        passkeyExportRequested(entry.path, passkeyOpen, passkeySecret, decodeURIComponent(file.toString().replace(/^file:\/\//, "")))
        passkeySecret = ""
        passkeyAction = ""
    }

    RowLayout {
        objectName: "detailsActions"
        visible: !details.embedded
        Layout.fillWidth: true
        spacing: theme.spaceS

        OverlayButton {
            objectName: "detailsBackButton"
            iconName: "back"
            Layout.preferredWidth: 40
            onClicked: details.closeRequested()
            hint: qsTr("Back")
            shortcut: details.shortcuts.back || ""
        }
        OverlayButton { objectName: "detailsOpenWindowButton"; iconName: "open"; text: qsTr("Open in window"); shortcut: details.shortcuts.openWindow || ""; enabled: details.fieldsLoaded; onClicked: details.openInWindowRequested(details.entry.path) }
        OverlayButton { objectName: "detailsHistoryButton"; iconName: "history"; text: qsTr("History"); shortcut: details.shortcuts.history || ""; enabled: details.fieldsLoaded; onClicked: details.historyRequested() }
        Item { Layout.fillWidth: true }
    }

    Timer {
        interval: 500
        repeat: true
        triggeredOnStart: true
        running: details.visible && details.pageActive && (!details.Window.window || details.Window.window.visible) && !!details.entry.hasTotp
        onTriggered: details.updateRemaining()
    }
}
