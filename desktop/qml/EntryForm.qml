import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: form
    property string originalPath: ""
    property string iconSource: ""
    property int maxCardsHeight: 520
    property var shortcuts: ({})
    property string cleanState: ""
    property string kind: "login"
    property bool creating: true
    property bool busy: false
    property bool sshKeys: false
    property bool showPassword: false
    property bool showTotp: false
    property bool showPrivateKey: false
    property bool totpExpanded: false
    property bool totpOptions: false
    property bool billingExpanded: false
    readonly property var billingFields: [
        { "name": "card.billing.name", "label": qsTr("Name", "person"), "placeholder": qsTr("if not the card holder") },
        { "name": "card.billing.email", "label": qsTr("Email"), "placeholder": "" },
        { "name": "card.billing.phone", "label": qsTr("Phone"), "placeholder": "" },
        { "name": "card.billing.line1", "label": qsTr("Address line 1"), "placeholder": "" },
        { "name": "card.billing.line2", "label": qsTr("Address line 2"), "placeholder": "" },
        { "name": "card.billing.city", "label": qsTr("City"), "placeholder": "" },
        { "name": "card.billing.region", "label": qsTr("State or region"), "placeholder": "" },
        { "name": "card.billing.postal", "label": qsTr("Postal code"), "placeholder": "" },
        { "name": "card.billing.country", "label": qsTr("Country"), "placeholder": "" }
    ]
    property string originalSnapshot: ""
    property string originalTotpUri: ""
    property bool loaded: true
    property var originalValues: ({})
    property var groups: []
    property var typedValue: (name, text) => text
    property var typedShown: (name, value) => value
    property var totpReplacement: (oldValue, newValue, site) => ""
    property var fieldProblem: (name, value) => ""
    property var renderMarkdown: (text, link, code) => ({ "blocks": [], "links": [], "head": "", "plain": text, "tooLarge": false })
    property var looksMarkdown: text => false
    property var listEdit: (text, cursor) => ({})
    property var highlightMarkdown: (document, colors) => {}
    property string originalMarkdown: ""
    property bool originalFormatted: false
    property string markdownChoice: ""
    property bool previewOpen: false
    readonly property bool previewFormatted: kind === "note" && previewOpen && markdownOn && notesField.text.trim().length > 0
    readonly property var previewDocument: previewFormatted ? renderMarkdown(notesField.text, theme.highlight.toString(), theme.mid.toString()) : ({ "blocks": [], "links": [], "head": "", "tooLarge": false })
    readonly property bool notesChanged: creating || notesField.text.replace(/\s+$/, "") !== (originalValues["notes"] || "").replace(/\s+$/, "")
    readonly property bool markdownBase: originalMarkdown === "on" || (originalMarkdown !== "off" && (notesChanged ? kind === "note" && looksMarkdown(notesField.text) : originalFormatted))
    readonly property bool markdownOn: markdownChoice.length > 0 ? markdownChoice === "on" : markdownBase
    readonly property string markdownColors: kind === "note" && markdownOn ? JSON.stringify({ "marker": theme.markup.toString(), "link": theme.highlight.toString(), "muted": theme.placeholderText.toString(), "rule": theme.faint.toString(), "code": theme.midlight.toString() }) : ""
    onMarkdownColorsChanged: highlightMarkdown(notesField.area.textDocument, markdownColors)
    readonly property bool markdownDetected: markdownChoice.length === 0 && originalMarkdown !== "on" && originalMarkdown !== "off" && markdownBase
    property bool canTrash: false
    property string passkey: ""
    property bool dropPasskey: false
    property var websites: [""]
    property bool noteWebsitesOpen: false
    readonly property bool hasWebsites: kind === "login" || kind === "card" || (kind === "note" && (noteWebsitesOpen || websites.some(line => line.trim().length > 0)))
    property var websiteInputs: ({})
    property var customFields: []
    property var protectedFields: []
    property bool newCustomHidden: false
    property string pendingTotpUri: ""
    property string replaceOldAccount: ""
    property string replaceNewAccount: ""
    property string replaceSite: ""
    property string replaceConfirmedUri: ""
    property bool replaceBeforeSave: false
    property bool duplicateOpen: false
    property string duplicatePath: ""
    property string duplicateMessage: ""
    signal openSavedRequested(string path)
    signal keepEditingRequested()
    property var groupOptions: []
    readonly property string rootGroupLabel: "\u0000general"
    readonly property string rootGroupDisplayLabel: qsTr("General")
    readonly property var kinds: ["login", "note", "card"].concat(sshKeys ? ["ssh"] : []).concat(["wifi"])
    readonly property var kindLabels: ({ "login": qsTr("Login"), "note": qsTr("Note"), "card": qsTr("Card"), "wifi": qsTr("Wi-Fi"), "ssh": qsTr("SSH key") })
    readonly property var editLabels: ({ "login": qsTr("Edit login"), "note": qsTr("Edit note"), "card": qsTr("Edit card"), "wifi": qsTr("Edit Wi-Fi network"), "ssh": qsTr("Edit SSH key") })
    readonly property bool hasPassword: kind === "login" || kind === "wifi"
    readonly property string network: kind === "wifi" ? usernameField.text.trim() : ""
    readonly property string networkTitle: network.length > 0 ? "Wi-Fi " + network : ""
    readonly property bool totpVisible: kind === "login" || totpExpanded || totpField.text.length > 0
    property alias group: groupField.editText
    property alias title: titleField.text
    property alias totpUri: totpField.text
    property string validationError: ""
    readonly property color dangerColor: theme.danger
    readonly property string titleRequiredMessage: qsTr("Title is required")
    readonly property string numberProblem: kind === "card" ? fieldProblem("card.number", numberField.text) : ""
    readonly property string expiryProblem: kind === "card" ? fieldProblem("card.expiry", expiryField.text) : ""
    property int websitesRevision: 0
    readonly property string websiteProblem: ((_, __) => kind === "login" || kind === "card" || kind === "note" ? fieldProblem("urls", websites.join("\n")) : "")(websitesRevision, websites)
    readonly property bool titled: kind === "wifi" ? network.length > 0 : titleField.text.trim().length > 0
    readonly property bool canSave: !busy && !validationError && loaded && titled
    readonly property string saveHint: !loaded || busy ? ""
        : !titled && kind === "wifi" ? qsTr("Add the network name to save this Wi-Fi network.")
        : !titled ? qsTr("Add a title to save this entry.")
        : validationError !== titleRequiredMessage ? validationError : ""
    spacing: theme.spaceXxl

    signal saveRequested(var request)
    signal generateRequested()
    signal totpCaptureRequested()
    signal edited()
    signal totpDiscarded()
    signal totpWaiting(string message)
    signal linkOpenRequested(string url)
    property bool cameraPresent: false
    signal totpScanRequested()
    signal copyValueRequested(string value, string message, bool sensitive)
    signal cancelRequested()
    signal closeRequested()
    signal trashRequested()

    component Card: Rectangle {
        default property alias content: cardColumn.data
        Layout.fillWidth: true
        implicitHeight: cardColumn.implicitHeight
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: theme.mid

        ColumnLayout {
            id: cardColumn
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: 0
        }
    }

    component WebsitesCard: Card {
        id: websitesCard
        property bool active: false
        objectName: active ? "entryWebsitesCard" : ""
        visible: active

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: theme.spaceL
            spacing: theme.spaceS

            Label { text: qsTr("Websites"); color: form.websiteProblem ? form.dangerColor : theme.placeholderText; font.pixelSize: theme.fontCaption }
            Label {
                objectName: websitesCard.active ? "entryWebsiteProblem" : ""
                visible: form.websiteProblem.length > 0
                Layout.fillWidth: true
                text: form.websiteProblem
                wrapMode: Text.WordWrap
                color: form.dangerColor
                font.pixelSize: theme.fontCaption
            }

            Repeater {
                model: websitesCard.active ? form.websites : []
                delegate: RowLayout {
                    required property string modelData
                    required property int index
                    Layout.fillWidth: true
                    spacing: theme.spaceXs

                    TextField {
                        id: websiteField
                        Accessible.name: qsTr("Websites")
                        objectName: index === 0 ? "entryUrlField" : "entryUrlField" + index
                        Layout.fillWidth: true
                        text: modelData
                        property int websiteIndex: index
                        Component.onCompleted: form.websiteInputs[index] = websiteField
                        Component.onDestruction: delete form.websiteInputs[index]
                        placeholderText: qsTr("website")
                        background: Item {}
                        color: theme.windowText
                        placeholderTextColor: theme.faint
                        selectionColor: theme.highlight
                        selectedTextColor: theme.highlightedText
                        font.pixelSize: theme.fontSmall
                        activeFocusOnTab: true
                        enabled: !form.busy
                        selectByMouse: true
                        onTextChanged: {
                            if (text !== modelData) {
                                form.setWebsite(index, text)
                            }
                        }
                        Keys.onReturnPressed: event => form.acceptField(event)
                        Keys.onEnterPressed: event => form.acceptField(event)
                    }
                    OverlayButton {
                        objectName: "entryRemoveWebsite:" + index
                        visible: form.websites.length > 1 || modelData.trim().length > 0
                        variant: "quiet"
                        implicitWidth: theme.controlHeightCompact
                        implicitHeight: theme.controlHeightCompact
                        iconName: "close"
                        enabled: !form.busy
                        onClicked: form.removeWebsite(index)
                        hint: qsTr("Remove %1").arg(modelData.trim() || qsTr("website"))
                    }
                }
            }

            OverlayButton {
                objectName: websitesCard.active ? "entryAddWebsite" : ""
                variant: "quiet"
                compact: true
                iconName: "plus"
                enabled: !form.busy
                text: qsTr("Add website")
                onClicked: form.addWebsite()
            }
        }
    }

    component FieldRow: Item {
        id: row
        property string label: ""
        property bool first: false
        property bool tall: false
        property bool stacked: false
        property string problemText: ""
        property bool problem: problemText.length > 0
        default property alias content: slot.data
        Layout.fillWidth: true
        implicitHeight: stacked ? slot.y + slot.implicitHeight + theme.spaceL
            : problem ? slot.implicitHeight + problemLabel.implicitHeight + theme.spaceM
            : Math.max(40, slot.implicitHeight + (tall ? 16 : 8))

        Rectangle {
            visible: !row.first
            anchors.left: parent.left
            anchors.leftMargin: theme.spaceXl
            anchors.right: parent.right
            height: 1
            color: theme.mid
        }
        Label {
            id: rowLabel
            x: 12
            width: row.stacked ? row.width - 24 : 118
            y: row.stacked ? 10 : (row.tall ? 12 : row.problem ? theme.spaceXs : (row.height - height) / 2)
            text: row.label
            elide: Text.ElideRight
            color: row.problem ? form.dangerColor : theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
        RowLayout {
            id: slot
            anchors.left: parent.left
            anchors.leftMargin: row.stacked ? theme.spaceXl : 134
            anchors.right: parent.right
            anchors.rightMargin: theme.spaceS
            y: row.stacked ? 28 : (row.tall ? 6 : row.problem ? theme.spaceXs : (row.height - height) / 2)
            spacing: theme.spaceXxs
        }
        Label {
            id: problemLabel
            objectName: row.objectName === "entryNumberRow" ? "entryNumberProblem" : row.objectName === "entryExpiryRow" ? "entryExpiryProblem" : ""
            visible: row.problem
            x: row.stacked ? theme.spaceXl : 134
            width: row.width - x - theme.spaceS
            y: slot.y + slot.implicitHeight + theme.spaceXxs
            text: row.problemText
            wrapMode: Text.WordWrap
            color: form.dangerColor
            font.pixelSize: theme.fontCaption
        }
    }

    component PlainField: TextField {
        property string mask: ""
        Layout.fillWidth: true
        background: Item {}
        leftPadding: 0
        rightPadding: theme.spaceXs
        topPadding: theme.spaceS
        bottomPadding: theme.spaceS
        color: theme.windowText
        placeholderTextColor: theme.faint
        selectionColor: theme.highlight
        selectedTextColor: theme.highlightedText
        font.pixelSize: theme.fontSmall
        activeFocusOnTab: true
        enabled: !form.busy
        selectByMouse: true
        onTextChanged: form.edited()
        onTextEdited: if (mask) form.applyMask(this)
        Keys.onReturnPressed: event => form.acceptField(event)
        Keys.onEnterPressed: event => form.acceptField(event)
        Keys.onTabPressed: event => {
            event.accepted = true
            form.focusNext((event.modifiers & Qt.ShiftModifier) !== 0)
        }
        Keys.onBacktabPressed: event => {
            event.accepted = true
            form.focusNext(true)
        }
        Keys.onEscapePressed: form.closeRequested()
    }

    component SecretField: RowLayout {
        id: secret
        property alias text: input.text
        property alias input: input
        property alias mask: input.mask
        property bool shown: false
        property string name: ""
        property string label: ""
        Layout.fillWidth: true
        spacing: theme.spaceXxs

        PlainField {
            id: input
            objectName: secret.name
            Accessible.name: secret.label
            font.family: "monospace"
            echoMode: secret.shown ? TextInput.Normal : TextInput.Password
        }
        OverlayButton {
            objectName: secret.name + "Show"
            variant: "quiet"
            implicitWidth: theme.controlHeightCompact
            implicitHeight: theme.controlHeightCompact
            iconName: secret.shown ? "eyeOff" : "eye"
            onClicked: secret.shown = !secret.shown
            hint: secret.shown ? qsTr("Hide") : qsTr("Show")
        }
    }

    component LongField: ScrollView {
        id: long
        property alias text: area.text
        property alias area: area
        property string name: ""
        property string placeholder: ""
        property string label: ""
        property int lines: 3
        property bool continuesLists: false
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(area.font.pixelSize * 1.45 * lines + 12, Math.min(area.implicitHeight, area.font.pixelSize * 1.45 * 9 + 12))
        clip: true

        TextArea {
            id: area
            objectName: long.name
            Accessible.name: long.label
            enabled: !form.busy
            background: Item {}
            leftPadding: 0
            rightPadding: theme.spaceXs
            topPadding: theme.spaceS
            bottomPadding: theme.spaceS
            placeholderText: long.placeholder
            placeholderTextColor: theme.faint
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            selectByMouse: true
            wrapMode: TextEdit.WrapAtWordBoundaryOrAnywhere
            font.pixelSize: theme.fontSmall
            font.family: long.name.startsWith("entrySsh") ? "monospace" : Qt.application.font.family
            onTextChanged: form.edited()
            Keys.onReturnPressed: event => event.accepted = long.continuesLists && event.modifiers === Qt.NoModifier && form.continueList(area)
            Keys.onEnterPressed: event => event.accepted = long.continuesLists && event.modifiers === Qt.KeypadModifier && form.continueList(area)
            Keys.onTabPressed: event => {
                event.accepted = true
                form.focusNext((event.modifiers & Qt.ShiftModifier) !== 0)
            }
            Keys.onBacktabPressed: event => {
                event.accepted = true
                form.focusNext(true)
            }
            Keys.onEscapePressed: form.closeRequested()
        }
    }

    function start(entry, isNew) {
        reset()
        originalPath = isNew ? "" : entry.path
        kind = entry.kind === "login" && (entry.tags || "").split(",").indexOf("wifi") >= 0 ? "wifi" : entry.kind || "login"
        creating = isNew
        loaded = isNew
        originalValues = ({})
        groupOptions = [rootGroupLabel].concat(groups.map(group => group.split(" / ").join("/")))
        groupField.creating = false
        groupField.editText = entry.group ? entry.group.split(" / ").join("/") : rootGroupLabel
        Qt.callLater(groupScroller.revealSelected)
        titleField.text = entry.title || ""
        usernameField.text = entry.username || ""
        websites = (entry.url || "").length > 0 ? entry.url.split("\n") : [""]
        customFields = []
        periodField.value = entry.totpPeriod || 30
        digitsField.value = entry.totpDigits || 6
        algorithmField.currentIndex = Math.max(0, algorithmField.model.indexOf(entry.totpAlgorithm || "SHA1"))
        markClean()
        edited()
        Qt.callLater(function() { titleField.forceActiveFocus() })
    }

    function offerGroup(group) {
        if (!groupField.touched) {
            groupField.editText = group ? group.split(" / ").join("/") : rootGroupLabel
            markClean()
        }
    }

    function normalizedBaseline(loadedValues) {
        const source = loadedValues || ({})
        const lines = (source["urls"] || "").split("\n").map(line => line.trim()).filter(line => line.length > 0)
        const result = { "notes": source["notes"] || "", "totp": (source["totp"] || "").trim() }
        if (hasPassword) {
            result["username"] = source["username"] || ""
            result["password"] = source["password"] || ""
            result["urls"] = lines.join("\n")
        } else if (kind === "card") {
            result["card.holder"] = source["card.holder"] || ""
            result["card.number"] = typedValue("card.number", source["card.number"] || "")
            result["card.expiry"] = typedValue("card.expiry", source["card.expiry"] || "")
            result["card.cvv"] = typedValue("card.cvv", source["card.cvv"] || "")
            result["card.pin"] = typedValue("card.pin", source["card.pin"] || "")
            for (const field of billingFields.filter(field => (source[field.name] || "").length > 0)) {
                result[field.name] = source[field.name]
            }
            result["urls"] = lines.join("\n")
        } else if (kind === "note") {
            result["urls"] = lines.join("\n")
        } else if (kind === "ssh") {
            result["ssh.public"] = (source["ssh.public"] || "").trim()
            result["ssh.private"] = (source["ssh.private"] || "").trim()
            result["ssh.passphrase"] = source["ssh.passphrase"] || ""
        }
        for (const key of Object.keys(source)) {
            if (!key.startsWith("custom.")) {
                continue
            }
            const name = key.slice(7).trim()
            if (name.length > 0) {
                result["custom." + name] = source[key] || ""
            }
        }
        return result
    }

    function applyValues(loadedValues, protectedList) {
        originalTotpUri = loadedValues["totp"] || ""
        protectedFields = protectedList || []
        const lines = (loadedValues["urls"] || "").split("\n")
        websites = lines.length > 0 && (lines.length > 1 || lines[0].trim().length > 0) ? lines : [""]
        customFields = Object.keys(loadedValues).filter(key => key.startsWith("custom.")).map(key => ({
            "name": key.slice(7),
            "value": loadedValues[key] || "",
            "hidden": protectedFields.indexOf(key) >= 0
        }))
        newCustomHidden = false
        usernameField.text = loadedValues["username"] || ""
        passwordField.text = loadedValues["password"] || ""
        holderField.text = loadedValues["card.holder"] || ""
        numberField.text = masked("card.number", loadedValues["card.number"])
        expiryField.text = masked("card.expiry", loadedValues["card.expiry"])
        cvvField.text = masked("card.cvv", loadedValues["card.cvv"])
        pinField.text = masked("card.pin", loadedValues["card.pin"])
        for (let index = 0; index < billingRepeater.count; ++index) {
            billingRepeater.itemAt(index).input.text = loadedValues[billingFields[index].name] || ""
        }
        billingExpanded = billingFields.some(field => (loadedValues[field.name] || "").length > 0)
        publicKeyField.text = loadedValues["ssh.public"] || ""
        privateKeyField.text = loadedValues["ssh.private"] || ""
        passphraseField.text = loadedValues["ssh.passphrase"] || ""
        notesField.text = loadedValues["notes"] || ""
        totpField.text = loadedValues["totp"] || ""
        passkey = loadedValues["passkey"] || ""
        dropPasskey = false
        syncTotpOptions()
    }

    function setOptions(options) {
        originalMarkdown = ["on", "off", "auto"].indexOf(options.markdown) >= 0 ? options.markdown : ""
        originalFormatted = !!options.formatted
    }

    function toggleMarkdown() {
        const wanted = !markdownOn
        markdownChoice = wanted === markdownBase ? "" : wanted ? "on" : "off"
        edited()
    }

    function setValues(loadedValues, snapshot, protectedList, options) {
        originalSnapshot = snapshot
        loaded = true
        duplicateOpen = false
        markdownChoice = ""
        setOptions(options || ({}))
        applyValues(loadedValues || ({}), protectedList || [])
        originalValues = normalizedBaseline(loadedValues)
        markClean()
        edited()
    }

    function reloadValues(loadedValues, snapshot, protectedList, options) {
        if (!loaded) {
            setValues(loadedValues, snapshot, protectedList, options)
            return
        }
        setOptions(options || ({ "markdown": originalMarkdown, "formatted": originalFormatted }))
        const dirty = changed()
        const dropped = dropPasskey
        const current = values()
        const merged = {}
        for (const name of Object.keys(loadedValues || {})) {
            const before = originalValues[name]
            const now = current[name]
            if (now === undefined && before !== undefined) {
                continue
            }
            const prior = before === undefined ? "" : before
            merged[name] = now !== undefined && now !== prior ? now : (loadedValues[name] || "")
        }
        for (const name of Object.keys(current)) {
            const before = originalValues[name] === undefined ? "" : originalValues[name]
            if (!(name in merged) && current[name] !== before) {
                merged[name] = current[name]
            }
        }
        applyValues(merged, protectedList || protectedFields)
        dropPasskey = dropped
        originalValues = normalizedBaseline(loadedValues)
        originalSnapshot = snapshot
        originalTotpUri = loadedValues["totp"] || ""
        markClean()
        if (dirty) {
            cleanState = "\u0000"
        }
        edited()
    }

    function setWebsite(index, text) {
        if (index < 0 || index >= websites.length) {
            return
        }
        websites[index] = text
        websitesRevision++
        edited()
    }

    function addWebsite() {
        websites = websites.concat([""])
        edited()
    }

    function removeWebsite(index) {
        if (websites.length <= 1) {
            websites = [""]
        } else {
            websites = websites.filter((_, at) => at !== index)
        }
        edited()
    }

    function addCustomField(name, value, hidden) {
        const trimmed = name.trim()
        if (trimmed.length === 0) {
            return
        }
        customFields = customFields.concat([{ "name": trimmed, "value": value || "", "hidden": !!hidden }])
        edited()
    }

    function setCustomText(index, key, text) {
        if (index >= 0 && index < customFields.length) {
            customFields[index][key] = text
            edited()
        }
    }

    function setCustomHidden(index, hidden) {
        customFields = customFields.map((field, at) => at === index ? Object.assign({}, field, { "hidden": hidden }) : field)
        edited()
    }

    function removeCustomField(index) {
        customFields = customFields.filter((_, at) => at !== index)
        edited()
    }

    function showDuplicate(path, message) {
        duplicatePath = path
        duplicateMessage = message
        duplicateOpen = true
    }

    function masked(name, value) {
        return typedShown(name, typedValue(name, value || ""))
    }

    function applyMask(field) {
        const atEnd = field.cursorPosition === field.text.length
        const position = field.cursorPosition
        const shown = masked(field.mask, field.text)
        if (shown === field.text) {
            return
        }
        field.text = shown
        field.cursorPosition = atEnd ? shown.length : Math.min(position, shown.length)
    }

    function removeBilling() {
        for (let index = 0; index < billingRepeater.count; ++index) {
            billingRepeater.itemAt(index).input.text = ""
        }
        billingExpanded = false
        Qt.callLater(function() { addBillingButton.forceActiveFocus() })
    }

    function state() {
        return JSON.stringify([kind, titleField.text, groupField.editText, values(), dropPasskey, websites, customFields, markdownChoice])
    }

    function markClean() {
        cleanState = state()
    }

    function changed() {
        return state() !== cleanState
    }

    function focusTitle() {
        titleField.forceActiveFocus()
    }

    function values() {
        const result = { "notes": notesField.text, "totp": totpField.text.trim() }
        if (hasPassword) {
            result["username"] = kind === "wifi" ? network : usernameField.text
            result["password"] = passwordField.text
            result["urls"] = websites.map(line => line.trim()).filter(line => line.length > 0).join("\n")
        } else if (kind === "card") {
            result["card.holder"] = holderField.text
            result["card.number"] = typedValue("card.number", numberField.text)
            result["card.expiry"] = typedValue("card.expiry", expiryField.text)
            result["card.cvv"] = typedValue("card.cvv", cvvField.text)
            result["card.pin"] = typedValue("card.pin", pinField.text)
            for (let index = 0; index < billingRepeater.count; ++index) {
                const text = billingRepeater.itemAt(index).input.text
                if (text.length > 0) {
                    result[billingFields[index].name] = text
                }
            }
            result["urls"] = websites.map(line => line.trim()).filter(line => line.length > 0).join("\n")
        } else if (kind === "note") {
            result["urls"] = websites.map(line => line.trim()).filter(line => line.length > 0).join("\n")
        } else if (kind === "ssh") {
            result["ssh.public"] = publicKeyField.text.trim()
            result["ssh.private"] = privateKeyField.text.trim()
            result["ssh.passphrase"] = passphraseField.text
        }
        for (const field of customFields) {
            const name = (field.name || "").trim()
            if (name.length > 0) {
                result["custom." + name] = field.value || ""
            }
        }
        return result
    }

    function changedValues() {
        const current = values()
        if (creating) {
            return current
        }
        const changed = {}
        for (const name of Object.keys(current)) {
            const before = originalValues[name]
            if (before === undefined) {
                if (current[name] !== "") {
                    changed[name] = current[name]
                }
            } else if (current[name] !== before) {
                changed[name] = current[name]
            }
        }
        for (const name of Object.keys(originalValues)) {
            if (name !== "passkey" && !(name in current)) {
                changed[name] = ""
            }
        }
        return changed
    }

    function chooseKind(value) {
        if (!creating || kind === value || kinds.indexOf(value) < 0) {
            return
        }
        kind = value
        if (value === "wifi") {
            totpField.clear()
            totpExpanded = false
            websites = [""]
        }
        edited()
        Qt.callLater(function() { titleField.forceActiveFocus() })
    }

    function setPassword(value) {
        passwordField.text = value
        passwordField.forceActiveFocus()
    }

    function setTotp(value, replace, oldAccount, newAccount, site) {
        if (replace) {
            pendingTotpUri = value
            replaceOldAccount = oldAccount || site
            replaceNewAccount = newAccount || site
            replaceSite = site || titleField.text.trim()
            replaceBeforeSave = false
            totpReplaceDialog.open()
            return
        }
        applyCapturedTotp(value)
    }

    function applyCapturedTotp(value) {
        const others = !creating && changed()
        applyTotp(value)
        const label = otpauthLabel(value)
        if (titleField.text.trim().length === 0 && label.issuer.length > 0) {
            titleField.text = label.issuer
        }
        if (kind === "login" && usernameField.text.trim().length === 0 && label.account.length > 0) {
            usernameField.text = label.account
        }
        edited()
        if (canSave) {
            submit(true, true, others)
        } else {
            totpWaiting(qsTr("The 2FA code is filled in. Add what is missing, then save."))
        }
    }

    function otpauthLabel(uri) {
        const match = /^otpauth:\/\/totp\/([^?]*)(?:\?(.*))?$/i.exec(uri.trim())
        if (!match) {
            return { "issuer": "", "account": "" }
        }
        const decode = text => { try { return decodeURIComponent(text.replace(/\+/g, " ")).trim() } catch (error) { return "" } }
        const label = decode(match[1])
        const colon = label.indexOf(":")
        const param = (match[2] || "").split("&").map(pair => pair.split("=")).find(pair => pair[0].toLowerCase() === "issuer")
        return {
            "issuer": param && param[1] ? decode(param[1]) : colon > 0 ? label.slice(0, colon).trim() : "",
            "account": colon >= 0 ? label.slice(colon + 1).trim() : label
        }
    }

    function applyTotp(value) {
        totpField.text = value
        syncTotpOptions()
        edited()
    }

    AppDialog {
        id: totpReplaceDialog
        objectName: "totpReplaceDialog"
        title: qsTr("Replace the code for %1 at %2?").arg(form.replaceNewAccount).arg(form.replaceSite)
        message: qsTr("The saved code is for %1.").arg(form.replaceOldAccount)
        messageObjectName: "totpReplaceMessage"
        acceptText: qsTr("Replace")
        rejectText: qsTr("Keep the old one")
        acceptObjectName: "totpReplaceAccept"
        rejectObjectName: "totpReplaceReject"
        onAccepted: {
            if (form.replaceBeforeSave) {
                form.replaceBeforeSave = false
                form.submit(true)
            } else {
                const uri = form.pendingTotpUri
                form.pendingTotpUri = ""
                form.replaceConfirmedUri = uri
                form.applyCapturedTotp(uri)
            }
        }
        onRejected: {
            if (form.replaceBeforeSave) {
                form.replaceBeforeSave = false
                form.pendingTotpUri = ""
            } else {
                form.totpDiscarded()
            }
        }
    }

    function reset() {
        originalPath = ""
        originalSnapshot = ""
        loaded = true
        originalValues = ({})
        kind = "login"
        groupField.editText = rootGroupLabel
        groupField.creating = false
        groupField.touched = false
        for (const field of [titleField, usernameField, passwordField, totpField]) {
            field.clear()
        }
        for (const field of [holderField, numberField, expiryField, cvvField, pinField, publicKeyField, privateKeyField, passphraseField, notesField]) {
            field.text = ""
        }
        for (let index = 0; index < billingRepeater.count; ++index) {
            billingRepeater.itemAt(index).input.text = ""
        }
        billingExpanded = false
        passkey = ""
        dropPasskey = false
        originalMarkdown = ""
        originalFormatted = false
        markdownChoice = ""
        previewOpen = false
        websites = [""]
        noteWebsitesOpen = false
        customFields = []
        protectedFields = []
        newCustomHidden = false
        duplicateOpen = false
        numberField.shown = false
        cvvField.shown = false
        pinField.shown = false
        passphraseField.shown = false
        showPassword = false
        showTotp = false
        showPrivateKey = false
        totpExpanded = false
        totpOptions = false
        originalTotpUri = ""
        pendingTotpUri = ""
        replaceOldAccount = ""
        replaceNewAccount = ""
        replaceSite = ""
        replaceConfirmedUri = ""
        replaceBeforeSave = false
        validationError = ""
    }

    function normalizedGroup() {
        const value = groupField.editText.trim()
        return value === rootGroupLabel ? "" : value
    }

    function syncTotpOptions() {
        if (!totpField.text.toLowerCase().startsWith("otpauth://totp/")) {
            return
        }
        const query = totpField.text.split("?").slice(1).join("?")
        for (const pair of query.split("&")) {
            const parts = pair.split("=")
            let key = ""
            let value = ""
            try {
                key = decodeURIComponent(parts.shift() || "").toLowerCase()
                value = decodeURIComponent((parts.join("=") || "").replace(/\+/g, " "))
            } catch (error) {
                continue
            }
            if (key === "period" && Number(value) >= 1 && Number(value) <= 300) {
                periodField.value = Number(value)
            } else if (key === "digits" && [6, 7, 8].indexOf(Number(value)) >= 0) {
                digitsField.value = Number(value)
            } else if (key === "algorithm" && algorithmField.model.indexOf(value.toUpperCase()) >= 0) {
                algorithmField.currentIndex = algorithmField.model.indexOf(value.toUpperCase())
            }
        }
    }

    function focusable() {
        const fields = [titleField, groupField]
        if (hasPassword) {
            fields.push(usernameField, passwordField)
        } else if (kind === "card") {
            fields.push(holderField, numberField.input, expiryField, cvvField.input, pinField.input)
            for (let index = 0; billingExpanded && index < billingRepeater.count; ++index) {
                fields.push(billingRepeater.itemAt(index).input)
            }
        }
        if (hasWebsites) {
            const ordered = Object.keys(websiteInputs).map(key => Number(key)).sort((a, b) => a - b)
            for (const key of ordered) {
                fields.push(websiteInputs[key])
            }
        } else if (kind === "ssh") {
            fields.push(publicKeyField.area)
            if (showPrivateKey) {
                fields.push(privateKeyField.area)
            }
            fields.push(passphraseField.input)
        }
        fields.push(notesField.area)
        if (totpVisible) {
            fields.push(totpField)
        }
        if (kind === "note") {
            fields.push(markdownOption)
        }
        if (creating) {
            for (let index = 0; index < kindRepeater.count; ++index) {
                fields.push(kindRepeater.itemAt(index))
            }
        }
        return fields
    }

    function dismiss() {
        if (groupField.creating) {
            groupField.finishNew(false)
        } else {
            closeRequested()
        }
    }

    function focusNext(reverse) {
        if (groupField.creating) {
            groupField.finishNew(true)
        }
        const fields = focusable()
        const current = Math.max(0, fields.findIndex(field => field.activeFocus))
        const nextField = fields[(current + (reverse ? fields.length - 1 : 1)) % fields.length]
        Qt.callLater(function() { nextField.forceActiveFocus() })
    }

    function automaticTitle() {
        const typed = titleField.text.trim()
        return kind === "wifi" && (typed.length === 0 || typed === "Wi-Fi " + (originalValues["username"] || "").trim())
    }

    function submit(confirmedReplace, captured, others) {
        if (groupField.creating) {
            groupField.finishNew(true)
        }
        if (!loaded || busy || validationError || !titled) {
            return
        }
        const currentTotp = totpField.text.trim()
        if (!confirmedReplace && !creating && currentTotp.length > 0 && currentTotp !== replaceConfirmedUri) {
            const oldTotp = originalTotpUri
            if (oldTotp.length > 0 && oldTotp !== currentTotp) {
                const answer = totpReplacement(oldTotp, currentTotp, titleField.text.trim())
                if (answer && answer.length > 0) {
                    try {
                        const replacement = JSON.parse(answer)
                        if (replacement.oldAccount) {
                            replaceOldAccount = replacement.oldAccount
                            replaceNewAccount = replacement.newAccount || titleField.text.trim()
                            replaceSite = titleField.text.trim()
                            pendingTotpUri = ""
                            replaceBeforeSave = true
                            totpReplaceDialog.open()
                            return
                        }
                    } catch (error) {}
                }
            }
        }
        const request = {
            "originalPath": originalPath,
            "kind": kind,
            "group": normalizedGroup(),
            "title": automaticTitle() ? networkTitle : titleField.text.trim(),
            "values": changedValues(),
            "period": periodField.value,
            "digits": digitsField.value,
            "algorithm": algorithmField.currentText,
            "snapshot": originalSnapshot
        }
        if (dropPasskey) {
            request["removePasskey"] = true
        }
        if (captured) {
            request["capturedTotp"] = true
            request["otherChanges"] = !!others
        }
        if (kind === "note" && markdownChoice.length > 0 && markdownChoice !== originalMarkdown) {
            request["markdown"] = markdownChoice
        }
        const protectedNames = customFields.filter(field => field.hidden && (field.name || "").trim().length > 0).map(field => "custom." + field.name.trim())
        if (protectedNames.length > 0) {
            request["protected"] = protectedNames
        }
        saveRequested(request)
    }

    MarkdownLinkDialog {
        id: previewLink
        objectName: "previewLinkDialog"
        onOpenRequested: target => form.linkOpenRequested(target)
        onCopyRequested: target => form.copyValueRequested(target, qsTr("%1 copied").arg(qsTr("Link")), form.protectedFields.indexOf("notes") >= 0)
    }

    function generate() {
        if (!hasPassword) {
            return
        }
        showPassword = true
        generateRequested()
    }

    function continueList(area) {
        if (area.selectedText.length > 0) {
            area.remove(area.selectionStart, area.selectionEnd)
        }
        const edit = listEdit(area.text, area.cursorPosition)
        if (edit.text === undefined) {
            return false
        }
        const before = area.text
        const after = edit.text
        let head = 0
        while (head < before.length && head < after.length && before[head] === after[head]) {
            ++head
        }
        let tail = 0
        while (tail < before.length - head && tail < after.length - head && before[before.length - 1 - tail] === after[after.length - 1 - tail]) {
            ++tail
        }
        const removed = before.length - head - tail
        const inserted = after.slice(head, after.length - tail)
        if (removed > 0) {
            area.remove(head, head + removed)
        }
        if (inserted.length > 0) {
            area.insert(head, inserted)
        }
        area.cursorPosition = edit.cursor
        return true
    }

    function acceptField(event) {
        if (event.modifiers & Qt.ControlModifier) {
            submit()
        } else {
            focusNext(false)
        }
    }

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceS

        OverlayButton {
            objectName: "laterButton"
            variant: "quiet"
            iconName: "back"
            Layout.preferredWidth: theme.controlHeight
            onClicked: form.cancelRequested()
            hint: qsTr("Cancel")
            shortcut: form.shortcuts.cancel || ""
        }
        Label {
            objectName: "entryFormHeading"
            Layout.fillWidth: true
            text: form.creating ? qsTr("New entry") : (form.editLabels[form.kind] || qsTr("Edit"))
            elide: Text.ElideRight
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
        }
        OverlayButton {
            objectName: "saveEntryButton"
            variant: "primary"
            iconName: "check"
            text: form.creating ? qsTr("Add entry") : qsTr("Save")
            shortcut: form.shortcuts.save || ""
            enabled: form.canSave
            onClicked: form.submit()
        }
    }

    Flow {
        objectName: "entryKinds"
        visible: form.creating
        Layout.fillWidth: true
        spacing: theme.spaceM

        Repeater {
            id: kindRepeater
            model: form.kinds

            Pill {
                required property string modelData
                objectName: "entryKindButton:" + modelData
                text: form.kindLabels[modelData]
                selected: form.kind === modelData
                toggleable: true
                enabled: !form.busy
                Accessible.role: Accessible.RadioButton
                onClicked: form.chooseKind(modelData)
            }
        }
    }

    Flickable {
        id: formFlick
        objectName: "entryFormFlick"
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredHeight: Math.min(cards.implicitHeight, form.maxCardsHeight)
        contentHeight: cards.implicitHeight
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: TesseraScrollBar {
            policy: formFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        }

        function reveal(item) {
            let current = item
            while (current && current !== cards) {
                current = current.parent
            }
            if (!current) {
                return
            }
            const top = item.mapToItem(cards, 0, 0).y
            if (top < contentY) {
                contentY = Math.max(0, top - 8)
            } else if (top + item.height > contentY + height) {
                contentY = Math.min(contentHeight - height, top + item.height - height + 8)
            }
        }

        ColumnLayout {
            id: cards
            width: formFlick.width - (formFlick.interactive ? theme.spaceXl : 0)
            spacing: theme.cardGap

            Card {
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.topMargin: theme.spaceL
                    Layout.bottomMargin: theme.spaceL
                    spacing: theme.spaceXl

                    EntryIcon {
                        title: titleField.text || form.kindLabels[form.kind]
                        source: form.iconSource
                        size: 40
                    }
                    PlainField {
                        id: titleField
                        Accessible.name: qsTr("Title")
                        objectName: "entryTitleField"
                        placeholderText: form.networkTitle || qsTr("Title")
                        font.pixelSize: theme.fontTitle
                        font.weight: Font.DemiBold
                    }
                }
                FieldRow {
                    label: qsTr("Group")
                    stacked: true

                    FocusScope {
                        id: groupField
                        objectName: "entryGroupField"
                        property string editText: form.rootGroupLabel
                        property bool creating: false
                        property bool touched: false
                        readonly property var chips: {
                            const options = form.groupOptions.map(name => ({ "name": name, "label": name === form.rootGroupLabel ? form.rootGroupDisplayLabel : name }))
                            const typed = editText.trim()
                            if (typed && form.groupOptions.indexOf(typed) < 0) {
                                options.push({ "name": typed, "label": qsTr("%1 · new").arg(typed) })
                            }
                            return options
                        }
                        Layout.fillWidth: true
                        Layout.preferredHeight: creating ? theme.controlHeightCompact : Math.min(groupChoices.implicitHeight, 2 * theme.controlHeightCompact + theme.spaceS)
                        activeFocusOnTab: true
                        enabled: !form.busy
                        onEditTextChanged: {
                            form.edited()
                            Qt.callLater(groupScroller.revealSelected)
                        }
                        onActiveFocusChanged: if (activeFocus) { Qt.callLater(groupScroller.revealSelected) }

                        function step(offset) {
                            const names = chips.map(chip => chip.name)
                            const index = Math.max(0, names.indexOf(editText))
                            editText = names[Math.max(0, Math.min(names.length - 1, index + offset))]
                            touched = true
                        }

                        readonly property string typedName: newGroup.text.trim()
                        readonly property bool typedValid: typedName.length > 0 && !typedName.includes("/")

                        function startNew() {
                            newGroup.text = ""
                            creating = true
                            Qt.callLater(function() { newGroup.forceActiveFocus() })
                        }

                        function finishNew(accept) {
                            if (accept && typedName && !typedValid) {
                                return
                            }
                            if (accept && typedValid) {
                                editText = form.groupOptions.find(option => option.toLowerCase() === typedName.toLowerCase()) || typedName
                                touched = true
                            }
                            creating = false
                            newGroup.focus = false
                            groupField.forceActiveFocus()
                        }

                        Keys.onLeftPressed: step(-1)
                        Keys.onRightPressed: {
                            if (chips.map(chip => chip.name).indexOf(editText) === chips.length - 1) {
                                startNew()
                            } else {
                                step(1)
                            }
                        }
                        Keys.onPressed: event => {
                            if (event.text.length === 1 && event.text >= " " && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))) {
                                event.accepted = true
                                startNew()
                                newGroup.text = event.text
                            }
                        }
                        Keys.onReturnPressed: event => form.acceptField(event)
                        Keys.onEnterPressed: event => form.acceptField(event)
                        Keys.onTabPressed: event => {
                            event.accepted = true
                            form.focusNext((event.modifiers & Qt.ShiftModifier) !== 0)
                        }
                        Keys.onBacktabPressed: event => {
                            event.accepted = true
                            form.focusNext(true)
                        }
                        Keys.onEscapePressed: form.closeRequested()

                        Flickable {
                            id: groupScroller
                            objectName: "groupScroller"
                            anchors.left: parent.left
                            anchors.right: parent.right
                            height: Math.min(groupChoices.implicitHeight, 2 * theme.controlHeightCompact + theme.spaceS)
                            visible: !groupField.creating
                            contentWidth: width
                            contentHeight: groupChoices.implicitHeight
                            interactive: contentHeight > height
                            boundsBehavior: Flickable.StopAtBounds
                            clip: true
                            onContentHeightChanged: Qt.callLater(revealSelected)
                            onWidthChanged: Qt.callLater(revealSelected)

                            function revealSelected() {
                                const index = groupField.chips.findIndex(chip => chip.name === groupField.editText)
                                const item = index >= 0 ? groupChoicesRepeater.itemAt(index) : null
                                if (!item) {
                                    return
                                }
                                if (item.y < contentY) {
                                    contentY = Math.max(0, item.y)
                                } else if (item.y + item.height > contentY + height) {
                                    contentY = Math.min(Math.max(0, contentHeight - height), item.y + item.height - height)
                                }
                            }

                            Flow {
                                id: groupChoices
                                objectName: "groupChoices"
                                width: groupScroller.width
                                spacing: theme.spaceS
                                Accessible.role: Accessible.List
                                Accessible.name: qsTr("Group")

                                Repeater {
                                    id: groupChoicesRepeater
                                    model: groupField.chips

                                    Pill {
                                        required property var modelData
                                        objectName: "groupChoice:" + modelData.name
                                        text: modelData.label
                                        selected: groupField.editText === modelData.name
                                        toggleable: true
                                        maximumWidth: Math.max(120, groupScroller.width - theme.spaceS)
                                        enabled: !form.busy
                                        focusPolicy: Qt.NoFocus
                                        Accessible.role: Accessible.RadioButton
                                        onClicked: {
                                            groupField.editText = modelData.name
                                            groupField.touched = true
                                            groupField.forceActiveFocus()
                                        }
                                    }
                                }
                                Pill {
                                    objectName: "groupChoiceExtra"
                                    text: qsTr("New group")
                                    iconName: "plus"
                                    maximumWidth: Math.max(120, groupScroller.width - theme.spaceS)
                                    enabled: !form.busy
                                    focusPolicy: Qt.NoFocus
                                    onClicked: groupField.startNew()
                                }
                            }
                        }
                        Rectangle {
                            visible: groupField.activeFocus && !groupField.creating
                            anchors.fill: groupScroller
                            anchors.margins: -theme.spaceXs
                            radius: theme.radiusM
                            color: "transparent"
                            border.width: 1
                            border.color: theme.highlight
                        }
                        RowLayout {
                            anchors.fill: parent
                            visible: groupField.creating
                            spacing: theme.spaceS

                            TextField {
                                id: newGroup
                                objectName: "newGroupField"
                                Layout.fillWidth: true
                                Layout.preferredHeight: 30
                                placeholderText: qsTr("New group name")
                                font.pixelSize: theme.fontSmall
                                color: theme.windowText
                                placeholderTextColor: theme.faint
                                selectionColor: theme.highlight
                                selectedTextColor: theme.highlightedText
                                leftPadding: theme.spaceXl
                                background: Rectangle {
                                    radius: theme.radiusM
                                    color: theme.window
                                    border.width: newGroup.text.includes("/") ? 1 : 0
                                    border.color: form.dangerColor
                                }
                                ToolTip.visible: newGroup.text.includes("/")
                                ToolTip.text: qsTr("Group names cannot contain /")
                                Keys.onReturnPressed: groupField.finishNew(true)
                                Keys.onEnterPressed: groupField.finishNew(true)
                                Keys.onEscapePressed: groupField.finishNew(false)
                            }
                            OverlayButton {
                                objectName: "addNewGroupButton"
                                variant: "quiet"
                                text: qsTr("Add")
                                Layout.preferredHeight: 30
                                enabled: groupField.typedValid
                                onClicked: groupField.finishNew(true)
                            }
                            OverlayButton {
                                objectName: "cancelNewGroupButton"
                                variant: "quiet"
                                text: qsTr("Cancel")
                                Layout.preferredHeight: 30
                                onClicked: groupField.finishNew(false)
                            }
                        }
                    }
                }
            }

            Card {
                visible: form.hasPassword

                FieldRow {
                    label: form.kind === "wifi" ? qsTr("Network") : qsTr("Username")
                    first: true
                    PlainField {
                        id: usernameField
                        objectName: "entryUsernameField"
                        placeholderText: form.kind === "wifi" ? qsTr("network name") : qsTr("name or email")
                        Accessible.name: form.kind === "wifi" ? qsTr("Network") : qsTr("Username")
                    }
                }
                FieldRow {
                    label: qsTr("Password")
                    PlainField {
                        id: passwordField
                        Accessible.name: qsTr("Password")
                        objectName: "entryPasswordField"
                        placeholderText: form.kind === "wifi" ? qsTr("leave empty for an open network") : qsTr("optional")
                        font.family: "monospace"
                        echoMode: form.showPassword ? TextInput.Normal : TextInput.Password
                    }
                    OverlayButton {
                        objectName: "passwordShowButton"
                        variant: "quiet"
                        implicitWidth: theme.controlHeightCompact
                        implicitHeight: theme.controlHeightCompact
                        iconName: form.showPassword ? "eyeOff" : "eye"
                        onClicked: form.showPassword = !form.showPassword
                        hint: form.showPassword ? qsTr("Hide") : qsTr("Show")
                    }
                    OverlayButton {
                        objectName: "generatePasswordButton"
                        variant: "quiet"
                        implicitWidth: theme.controlHeightCompact
                        implicitHeight: theme.controlHeightCompact
                        iconName: "generate"
                        enabled: !form.busy
                        onClicked: form.generate()
                        hint: qsTr("Generate")
                    }
                }
            }

            Card {
                visible: form.kind === "card"

                FieldRow {
                    label: qsTr("Card holder")
                    first: true
                    PlainField { id: holderField; objectName: "entryCardHolderField"; placeholderText: qsTr("as printed on the card"); Accessible.name: qsTr("Card holder") }
                }
                FieldRow {
                    objectName: "entryNumberRow"
                    label: qsTr("Number")
                    problemText: form.numberProblem
                    SecretField { id: numberField; name: "entryCardNumberField"; mask: "card.number"; label: qsTr("Number") }
                }
                FieldRow {
                    objectName: "entryExpiryRow"
                    label: qsTr("Expiry")
                    problemText: form.expiryProblem
                    PlainField { id: expiryField; objectName: "entryCardExpiryField"; placeholderText: qsTr("MM/YY"); mask: "card.expiry"; Accessible.name: qsTr("Expiry") }
                }
                FieldRow {
                    label: qsTr("CVV")
                    SecretField { id: cvvField; name: "entryCardCvvField"; mask: "card.cvv"; label: qsTr("CVV") }
                }
                FieldRow {
                    label: qsTr("PIN")
                    SecretField { id: pinField; name: "entryCardPinField"; mask: "card.pin"; label: qsTr("PIN") }
                }
            }

            OverlayButton {
                id: addBillingButton
                objectName: "addBillingButton"
                visible: form.kind === "card" && !form.billingExpanded
                variant: "quiet"
                Layout.alignment: Qt.AlignLeft
                compact: true
                iconName: "plus"
                text: qsTr("Add a billing address")
                onClicked: {
                    form.billingExpanded = true
                    Qt.callLater(function() { billingRepeater.itemAt(0).input.forceActiveFocus() })
                }
            }

            Card {
                objectName: "entryBilling"
                visible: form.kind === "card" && form.billingExpanded

                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceS
                    Layout.topMargin: theme.spaceXs

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Billing address")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                    }
                    OverlayButton {
                        objectName: "removeBillingButton"
                        variant: "quiet"
                        compact: true
                        text: qsTr("Remove")
                        enabled: !form.busy
                        onClicked: form.removeBilling()
                    }
                }
                Repeater {
                    id: billingRepeater
                    model: form.billingFields

                    FieldRow {
                        id: billingRow
                        required property var modelData
                        required property int index
                        property alias input: billingInput
                        label: modelData.label
                        first: index === 0

                        PlainField {
                            id: billingInput
                            objectName: "entryBillingField:" + billingRow.modelData.name
                            placeholderText: billingRow.modelData.placeholder
                            Accessible.name: billingRow.modelData.label
                        }
                    }
                }
            }

            Card {
                objectName: "entryPasskey"
                visible: form.passkey.length > 0

                FieldRow {
                    label: qsTr("Passkey")
                    first: true

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            Layout.fillWidth: true
                            text: form.passkey
                            elide: Text.ElideRight
                            color: form.dropPasskey ? theme.faint : theme.windowText
                            font.pixelSize: theme.fontSmall
                            font.strikeout: form.dropPasskey
                        }
                        OverlayButton {
                            objectName: "entryPasskeyRemove"
                            variant: form.dropPasskey ? "quiet" : "danger"
                            implicitHeight: 26
                            compact: true
                            text: form.dropPasskey ? qsTr("Keep") : qsTr("Remove")
                            enabled: !form.busy
                            onClicked: {
                                form.dropPasskey = !form.dropPasskey
                                form.edited()
                            }
                        }
                    }
                }
                Label {
                    visible: form.dropPasskey
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.bottomMargin: theme.spaceM
                    text: qsTr("Removed when you save. The site still lists this passkey until you remove it there too.")
                    wrapMode: Text.WordWrap
                    color: theme.warning
                    font.pixelSize: theme.fontCaption
                }
            }

            WebsitesCard {
                active: form.kind === "login" || form.kind === "card"
            }

            Card {
                visible: form.kind === "ssh"

                FieldRow {
                    label: qsTr("Public key")
                    first: true
                    tall: true
                    LongField { id: publicKeyField; name: "entrySshPublicField"; label: qsTr("Public key"); placeholder: qsTr("ssh-ed25519 AAAA…"); lines: 2 }
                }
                FieldRow {
                    label: qsTr("Private key")
                    tall: form.showPrivateKey

                    LongField {
                        id: privateKeyField
                        name: "entrySshPrivateField"
                        label: qsTr("Private key")
                        visible: form.showPrivateKey
                        placeholder: qsTr("-----BEGIN OPENSSH PRIVATE KEY-----")
                        lines: 4
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: !form.showPrivateKey
                        text: privateKeyField.text ? qsTr("Hidden · %n line(s)", "", privateKeyField.text.split("\n").length) : qsTr("Not set")
                        color: theme.faint
                        font.pixelSize: theme.fontSmall
                    }
                    OverlayButton {
                        objectName: "privateKeyShowButton"
                        variant: "quiet"
                        implicitHeight: 28
                        compact: true
                        Layout.alignment: Qt.AlignTop
                        text: form.showPrivateKey ? qsTr("Hide") : privateKeyField.text ? qsTr("Show") : qsTr("Paste or type")
                        onClicked: {
                            form.showPrivateKey = !form.showPrivateKey
                            if (form.showPrivateKey) {
                                Qt.callLater(function() { privateKeyField.area.forceActiveFocus() })
                            }
                        }
                    }
                }
                FieldRow {
                    label: qsTr("Passphrase")
                    SecretField { id: passphraseField; name: "entrySshPassphraseField"; label: qsTr("Passphrase") }
                }
            }

            Card {
                FieldRow {
                    label: qsTr("Notes")
                    first: true
                    tall: true
                    stacked: form.kind === "note"
                    LongField { id: notesField; name: "entryNotesField"; label: qsTr("Notes"); continuesLists: form.kind === "note" && form.markdownOn; placeholder: form.kind === "note" ? qsTr("Write anything") : qsTr("optional"); lines: form.kind === "note" ? 7 : 2 }
                }
            }

            OverlayButton {
                objectName: "markdownPreviewButton"
                visible: form.kind === "note"
                variant: "quiet"
                Layout.alignment: Qt.AlignLeft
                Layout.topMargin: theme.spaceXs - form.spacing
                compact: true
                iconName: form.previewOpen ? "eyeOff" : "eye"
                text: form.previewOpen ? qsTr("Hide preview") : qsTr("Preview")
                onClicked: form.previewOpen = !form.previewOpen
            }

            OverlayButton {
                objectName: "entryNoteAddWebsite"
                visible: form.kind === "note" && !form.hasWebsites
                Layout.alignment: Qt.AlignLeft
                Layout.topMargin: theme.spaceXs - form.spacing
                variant: "quiet"
                compact: true
                iconName: "plus"
                enabled: !form.busy
                text: qsTr("Add website")
                onClicked: {
                    form.noteWebsitesOpen = true
                    Qt.callLater(() => form.websiteInputs[0] && form.websiteInputs[0].forceActiveFocus())
                }
            }

            WebsitesCard {
                active: form.kind === "note" && form.hasWebsites
            }

            Card {
                objectName: "markdownPreview"
                visible: form.kind === "note" && form.previewOpen

                Label {
                    objectName: "markdownPreviewEmpty"
                    visible: notesField.text.trim().length === 0
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXl
                    text: qsTr("Nothing to preview yet.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                MarkdownView {
                    objectName: "markdownPreviewFormatted"
                    visible: form.previewFormatted && !form.previewDocument.tooLarge
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXl
                    fontSize: theme.fontSmall
                    document: visible ? form.previewDocument : ({ "blocks": [], "links": [] })
                    onLinkRequested: link => previewLink.show(link)
                }
                Label {
                    objectName: "markdownPreviewTooLarge"
                    visible: form.previewFormatted && !!form.previewDocument.tooLarge
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.topMargin: theme.spaceXl
                    text: qsTr("This note is too long to format and is shown as plain text.")
                    wrapMode: Text.WordWrap
                    color: theme.placeholderText
                    font.pixelSize: theme.fontCaption
                }
                Label {
                    objectName: "markdownPreviewPlain"
                    visible: notesField.text.trim().length > 0 && (!form.markdownOn || !!form.previewDocument.tooLarge)
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXl
                    text: notesField.text
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                    color: theme.windowText
                    font.pixelSize: theme.fontSmall
                }
            }

            OverlayButton {
                objectName: "addTotpButton"
                visible: !form.totpVisible && form.kind !== "wifi"
                variant: "quiet"
                Layout.alignment: Qt.AlignLeft
                compact: true
                iconName: "plus"
                text: qsTr("Add a one-time code")
                onClicked: {
                    form.totpExpanded = true
                    Qt.callLater(function() { totpField.forceActiveFocus() })
                }
            }

            Card {
                objectName: "totpCard"
                visible: form.totpVisible

                FieldRow {
                    label: qsTr("One-time code")
                    first: true

                    PlainField {
                        id: totpField
                        Accessible.name: qsTr("One-time code")
                        objectName: "entryTotpField"
                        placeholderText: qsTr("Secret")
                        font.family: "monospace"
                        echoMode: form.showTotp ? TextInput.Normal : TextInput.Password
                        onTextChanged: {
                            if (activeFocus) {
                                form.syncTotpOptions()
                            }
                            if (text.trim().length === 0) {
                                form.totpOptions = false
                            }
                            form.edited()
                        }
                    }
                    OverlayButton {
                        objectName: "totpShowButton"
                        variant: "quiet"
                        implicitWidth: theme.controlHeightCompact
                        implicitHeight: theme.controlHeightCompact
                        iconName: form.showTotp ? "eyeOff" : "eye"
                        onClicked: form.showTotp = !form.showTotp
                        hint: form.showTotp ? qsTr("Hide") : qsTr("Show")
                    }
                    OverlayButton {
                        objectName: "entryTotpCameraButton"
                        visible: form.cameraPresent
                        variant: "quiet"
                        iconName: "camera"
                        implicitHeight: theme.controlHeightCompact
                        implicitWidth: theme.controlHeightCompact
                        enabled: !form.busy
                        hint: qsTr("Scan a QR code with the camera")
                        onClicked: form.totpScanRequested()
                    }
                    OverlayButton {
                        objectName: "entryTotpQrButton"
                        variant: "quiet"
                        iconName: "qr"
                        implicitHeight: theme.controlHeightCompact
                        implicitWidth: theme.controlHeightCompact
                        enabled: !form.busy
                        hint: qsTr("Read a QR code from the screen")
                        onClicked: form.totpCaptureRequested()
                    }
                }
            }
            OverlayButton {
                objectName: "totpOptionsButton"
                visible: form.totpVisible && totpField.text.trim().length > 0
                variant: "quiet"
                Layout.alignment: Qt.AlignLeft
                compact: true
                iconName: form.totpOptions ? "chevronDown" : "chevronRight"
                text: qsTr("Advanced")
                onClicked: form.totpOptions = !form.totpOptions
            }
            Reveal {
                open: form.totpVisible && form.totpOptions && totpField.text.trim().length > 0

                Card {
                    objectName: "totpAdvancedPanel"

                    FieldRow {
                        label: qsTr("Seconds")
                        first: true
                        TesseraSpinBox {
                            id: periodField
                            objectName: "entryTotpPeriod"
                            from: 1
                            to: 300
                            value: 30
                            editable: true
                            enabled: !form.busy
                            Layout.fillWidth: true
                            Layout.preferredHeight: 30
                            font.pixelSize: theme.fontCaption
                            Keys.onEscapePressed: form.closeRequested()
                        }
                    }
                    FieldRow {
                        label: qsTr("Digits")
                        TesseraSpinBox {
                            id: digitsField
                            objectName: "entryTotpDigits"
                            from: 6
                            to: 8
                            value: 6
                            editable: true
                            enabled: !form.busy
                            Layout.preferredWidth: 110
                            Layout.preferredHeight: 30
                            font.pixelSize: theme.fontCaption
                            Keys.onEscapePressed: form.closeRequested()
                        }
                    }
                    FieldRow {
                        label: qsTr("Algorithm")
                        TesseraComboBox {
                            id: algorithmField
                            objectName: "entryTotpAlgorithm"
                            model: ["SHA1", "SHA256", "SHA512"]
                            enabled: !form.busy
                            Layout.preferredWidth: 120
                            Layout.preferredHeight: 30
                            font.pixelSize: theme.fontCaption
                            Keys.onEscapePressed: form.closeRequested()
                        }
                    }
                }
            }
            Card {
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceL
                    spacing: theme.spaceS

                    Label { text: qsTr("Custom fields"); color: theme.placeholderText; font.pixelSize: theme.fontCaption }

                    Repeater {
                        model: form.customFields
                        delegate: RowLayout {
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            spacing: theme.spaceXs

                            TextField {
                                objectName: "entryCustomName:" + index
                                Layout.preferredWidth: 120
                                text: modelData.name
                                onTextChanged: if (text !== modelData.name) form.setCustomText(index, "name", text)
                                placeholderText: qsTr("Name")
                                background: Item {}
                                color: theme.windowText
                                placeholderTextColor: theme.faint
                                selectionColor: theme.highlight
                                selectedTextColor: theme.highlightedText
                                font.pixelSize: theme.fontSmall
                                activeFocusOnTab: true
                                enabled: !form.busy
                                selectByMouse: true
                            }
                            TextField {
                                objectName: "entryCustomValue:" + index
                                Layout.fillWidth: true
                                text: modelData.value
                                onTextChanged: if (text !== modelData.value) form.setCustomText(index, "value", text)
                                echoMode: modelData.hidden ? TextInput.Password : TextInput.Normal
                                font.family: modelData.hidden ? "monospace" : Qt.application.font.family
                                placeholderText: qsTr("Value")
                                background: Item {}
                                color: theme.windowText
                                placeholderTextColor: theme.faint
                                selectionColor: theme.highlight
                                selectedTextColor: theme.highlightedText
                                font.pixelSize: theme.fontSmall
                                activeFocusOnTab: true
                                enabled: !form.busy
                                selectByMouse: true
                            }
                            OverlayButton {
                                objectName: "entryCustomHidden:" + index
                                variant: "quiet"
                                implicitWidth: theme.controlHeightCompact
                                implicitHeight: theme.controlHeightCompact
                                iconName: modelData.hidden ? "lock" : "unlock"
                                enabled: !form.busy
                                onClicked: form.setCustomHidden(index, !modelData.hidden)
                                Accessible.name: modelData.hidden ? qsTr("Hidden") : qsTr("Visible")
                                hint: modelData.hidden ? qsTr("Hidden") : qsTr("Visible")
                            }
                            OverlayButton {
                                objectName: "entryCustomRemove:" + index
                                variant: "quiet"
                                implicitWidth: theme.controlHeightCompact
                                implicitHeight: theme.controlHeightCompact
                                iconName: "close"
                                enabled: !form.busy
                                onClicked: form.removeCustomField(index)
                                hint: qsTr("Remove %1").arg(modelData.name || qsTr("Value"))
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: theme.spaceXs

                        TextField {
                            id: newCustomName
                            objectName: "entryCustomNewName"
                            Layout.preferredWidth: 120
                            placeholderText: qsTr("Field name")
                            background: Item {}
                            color: theme.windowText
                            placeholderTextColor: theme.faint
                            selectionColor: theme.highlight
                            selectedTextColor: theme.highlightedText
                            font.pixelSize: theme.fontSmall
                            activeFocusOnTab: true
                            enabled: !form.busy
                            selectByMouse: true
                        }
                        TextField {
                            id: newCustomValue
                            objectName: "entryCustomNewValue"
                            Layout.fillWidth: true
                            echoMode: form.newCustomHidden ? TextInput.Password : TextInput.Normal
                            font.family: form.newCustomHidden ? "monospace" : Qt.application.font.family
                            placeholderText: qsTr("Value")
                            background: Item {}
                            color: theme.windowText
                            placeholderTextColor: theme.faint
                            selectionColor: theme.highlight
                            selectedTextColor: theme.highlightedText
                            font.pixelSize: theme.fontSmall
                            activeFocusOnTab: true
                            enabled: !form.busy
                            selectByMouse: true
                        }
                        OverlayButton {
                            objectName: "entryCustomAddHidden"
                            variant: "quiet"
                            implicitWidth: theme.controlHeightCompact
                            implicitHeight: theme.controlHeightCompact
                            iconName: form.newCustomHidden ? "lock" : "unlock"
                            enabled: !form.busy
                            onClicked: form.newCustomHidden = !form.newCustomHidden
                            Accessible.name: form.newCustomHidden ? qsTr("Hidden") : qsTr("Visible")
                            hint: form.newCustomHidden ? qsTr("Hidden") : qsTr("Visible")
                        }
                        OverlayButton {
                            objectName: "entryCustomAdd"
                            compact: true
                            iconName: "plus"
                            enabled: !form.busy && newCustomName.text.trim().length > 0
                            text: qsTr("Add")
                            onClicked: {
                                form.addCustomField(newCustomName.text, newCustomValue.text, form.newCustomHidden)
                                newCustomName.text = ""
                                newCustomValue.text = ""
                                form.newCustomHidden = false
                            }
                        }
                    }
                }
            }

            Label {
                visible: form.kind === "note"
                Layout.topMargin: theme.spaceXs
                Layout.leftMargin: theme.spaceXs
                text: qsTr("Options")
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
                font.weight: Font.DemiBold
                font.letterSpacing: 0.6
                font.capitalization: Font.AllUppercase
            }
            Card {
                objectName: "optionsCard"
                visible: form.kind === "note"

                Item {
                    id: markdownOption
                    objectName: "optionMarkdown"
                    Layout.fillWidth: true
                    implicitHeight: optionLine.implicitHeight + 2 * theme.spaceL
                    activeFocusOnTab: true
                    enabled: !form.busy
                    Accessible.role: Accessible.CheckBox
                    Accessible.name: qsTr("Formatting (Markdown)")
                    Accessible.description: qsTr("Shows headings, lists and links.")
                    Accessible.checkable: true
                    Accessible.checked: form.markdownOn
                    Accessible.onPressAction: form.toggleMarkdown()
                    Accessible.onToggleAction: form.toggleMarkdown()
                    Keys.onSpacePressed: form.toggleMarkdown()
                    Keys.onReturnPressed: form.toggleMarkdown()
                    Keys.onEnterPressed: form.toggleMarkdown()
                    Keys.onEscapePressed: form.closeRequested()

                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: 2
                        radius: theme.radiusM
                        color: optionMouse.pressed ? theme.mid : optionMouse.containsMouse ? theme.midlight : "transparent"
                        border.width: markdownOption.activeFocus ? 1 : 0
                        border.color: theme.highlight
                    }
                    RowLayout {
                        id: optionLine
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: theme.spaceXl
                        anchors.rightMargin: theme.spaceXl
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: theme.spaceXl

                        Rectangle {
                            objectName: "optionMarkdownMark"
                            Layout.alignment: Qt.AlignVCenter
                            implicitWidth: 20
                            implicitHeight: 20
                            radius: width / 2
                            color: form.markdownOn ? theme.highlight : "transparent"
                            border.width: form.markdownOn ? 0 : 1.5
                            border.color: theme.placeholderText

                            Icon {
                                anchors.centerIn: parent
                                visible: form.markdownOn
                                name: "check"
                                color: theme.highlightedText
                                size: 12
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: theme.spaceXxs

                            Label {
                                Layout.fillWidth: true
                                text: qsTr("Formatting (Markdown)")
                                wrapMode: Text.WordWrap
                                color: theme.windowText
                                font.pixelSize: theme.fontBody
                            }
                            Label {
                                Layout.fillWidth: true
                                text: qsTr("Shows headings, lists and links.")
                                wrapMode: Text.WordWrap
                                color: theme.placeholderText
                                font.pixelSize: theme.fontSmall
                            }
                            Label {
                                objectName: "optionMarkdownDetected"
                                visible: form.markdownDetected
                                Layout.fillWidth: true
                                text: qsTr("Detected")
                                color: theme.placeholderText
                                font.pixelSize: theme.fontCaption
                            }
                        }
                    }
                    MouseArea {
                        id: optionMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: form.toggleMarkdown()
                    }
                }
            }

        }
    }

    Connections {
        target: form.Window.window
        function onActiveFocusItemChanged() {
            formFlick.reveal(form.Window.activeFocusItem)
        }
    }

    RowLayout {
        objectName: "entryFormFooter"
        visible: form.saveHint.length > 0 || trashButton.visible
        Layout.fillWidth: true
        spacing: theme.spaceM

        OverlayButton {
            id: trashButton
            objectName: "entryTrashButton"
            visible: form.canTrash && !form.creating && form.originalPath.length > 0
            variant: "dangerQuiet"
            compact: true
            iconName: "trash"
            text: qsTr("Move to trash")
            enabled: !form.busy
            onClicked: form.trashRequested()
        }
        Label {
            objectName: "entrySaveHint"
            Layout.fillWidth: true
            text: form.saveHint
            horizontalAlignment: trashButton.visible ? Text.AlignRight : Text.AlignLeft
            wrapMode: Text.WordWrap
            color: form.validationError && form.validationError !== form.titleRequiredMessage ? form.dangerColor : theme.placeholderText
            font.pixelSize: theme.fontCaption
        }
    }
}
