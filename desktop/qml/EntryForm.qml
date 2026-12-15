import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: form
    property string originalPath: ""
    property int maxCardsHeight: 520
    property string cleanState: ""
    property string kind: "login"
    property bool creating: true
    property bool busy: false
    property bool sshKeys: false
    property bool showPassword: false
    property bool showTotp: false
    property bool showPrivateKey: false
    property bool totpExpanded: false
    property bool generatorExpanded: false
    property bool totpOptions: false
    property string originalSnapshot: ""
    property var groups: []
    property var groupOptions: []
    readonly property string rootGroupLabel: "General"
    readonly property var kinds: ["login", "note", "card"].concat(sshKeys ? ["ssh"] : [])
    readonly property var kindLabels: ({ "login": "Login", "note": "Note", "card": "Card", "ssh": "SSH key" })
    readonly property bool totpVisible: kind === "login" || totpExpanded || totpField.text.length > 0
    property alias group: groupField.editText
    property alias title: titleField.text
    property alias totpUri: totpField.text
    property string validationError: ""
    readonly property color dangerColor: theme.danger
    spacing: 8

    signal saveRequested(var request)
    signal generateRequested(int length, bool lower, bool upper, bool digits, bool special, bool excludeSimilar)
    signal totpCaptureRequested()
    signal edited()
    signal cancelRequested()
    signal closeRequested()

    component Card: Rectangle {
        default property alias content: cardColumn.data
        Layout.fillWidth: true
        implicitHeight: cardColumn.implicitHeight
        radius: 10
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

    component FieldRow: Item {
        id: row
        property string label: ""
        property bool first: false
        property bool tall: false
        default property alias content: slot.data
        Layout.fillWidth: true
        implicitHeight: Math.max(40, slot.implicitHeight + (tall ? 16 : 8))

        Rectangle {
            visible: !row.first
            anchors.left: parent.left
            anchors.leftMargin: 12
            anchors.right: parent.right
            height: 1
            color: theme.mid
        }
        Label {
            id: rowLabel
            x: 12
            width: 96
            y: row.tall ? 12 : (row.height - height) / 2
            text: row.label
            elide: Text.ElideRight
            color: theme.placeholderText
            font.pixelSize: 11
        }
        RowLayout {
            id: slot
            anchors.left: parent.left
            anchors.leftMargin: 112
            anchors.right: parent.right
            anchors.rightMargin: 6
            y: row.tall ? 6 : (row.height - height) / 2
            spacing: 2
        }
    }

    component PlainField: TextField {
        Layout.fillWidth: true
        background: Item {}
        leftPadding: 0
        rightPadding: 4
        topPadding: 6
        bottomPadding: 6
        color: theme.windowText
        placeholderTextColor: theme.faint
        selectionColor: theme.highlight
        selectedTextColor: theme.highlightedText
        font.pixelSize: 12
        activeFocusOnTab: true
        enabled: !form.busy
        selectByMouse: true
        onTextChanged: form.edited()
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
        property bool shown: false
        property string name: ""
        Layout.fillWidth: true
        spacing: 2

        PlainField {
            id: input
            objectName: secret.name
            font.family: secret.shown ? "monospace" : Qt.application.font.family
            echoMode: secret.shown ? TextInput.Normal : TextInput.Password
        }
        OverlayButton {
            objectName: secret.name + "Show"
            variant: "quiet"
            implicitWidth: 52
            implicitHeight: 28
            fontSize: 11
            text: secret.shown ? "Hide" : "Show"
            onClicked: secret.shown = !secret.shown
        }
    }

    component LongField: ScrollView {
        id: long
        property alias text: area.text
        property alias area: area
        property string name: ""
        property string placeholder: ""
        property int lines: 3
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(area.font.pixelSize * 1.45 * lines + 12, Math.min(area.implicitHeight, area.font.pixelSize * 1.45 * 9 + 12))
        clip: true

        TextArea {
            id: area
            objectName: long.name
            enabled: !form.busy
            background: Item {}
            leftPadding: 0
            rightPadding: 4
            topPadding: 6
            bottomPadding: 6
            placeholderText: long.placeholder
            placeholderTextColor: theme.faint
            color: theme.windowText
            selectionColor: theme.highlight
            selectedTextColor: theme.highlightedText
            selectByMouse: true
            wrapMode: TextEdit.WrapAnywhere
            font.pixelSize: 12
            font.family: long.name.startsWith("entrySsh") ? "monospace" : Qt.application.font.family
            onTextChanged: form.edited()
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

    component Chip: Rectangle {
        id: chip
        property bool checked: true
        property string text: ""
        implicitWidth: chipLabel.implicitWidth + 22
        implicitHeight: 28
        radius: 14
        color: checked ? theme.selection : "transparent"
        border.width: 1
        border.color: checked ? theme.highlight : theme.mid

        Label {
            id: chipLabel
            anchors.centerIn: parent
            text: chip.text
            color: chip.checked ? theme.windowText : theme.placeholderText
            font.pixelSize: 11
        }
        MouseArea {
            anchors.fill: parent
            enabled: !form.busy
            onClicked: chip.checked = !chip.checked
        }
    }

    function start(entry, isNew) {
        reset()
        originalPath = isNew ? "" : entry.path
        kind = entry.kind || "login"
        creating = isNew
        groupOptions = [rootGroupLabel].concat(groups.map(group => group.split(" / ").join("/")))
        groupField.creating = false
        groupField.editText = entry.group ? entry.group.split(" / ").join("/") : rootGroupLabel
        titleField.text = entry.title || ""
        usernameField.text = entry.username || ""
        urlField.text = entry.url || ""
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

    function setValues(values, snapshot) {
        originalSnapshot = snapshot
        usernameField.text = values["username"] || ""
        urlField.text = values["urls"] || ""
        passwordField.text = values["password"] || ""
        holderField.text = values["card.holder"] || ""
        numberField.text = values["card.number"] || ""
        expiryField.text = values["card.expiry"] || ""
        cvvField.text = values["card.cvv"] || ""
        pinField.text = values["card.pin"] || ""
        publicKeyField.text = values["ssh.public"] || ""
        privateKeyField.text = values["ssh.private"] || ""
        passphraseField.text = values["ssh.passphrase"] || ""
        notesField.text = values["notes"] || ""
        totpField.text = values["totp"] || ""
        syncTotpOptions()
        markClean()
        edited()
    }

    function state() {
        return JSON.stringify([kind, titleField.text, groupField.editText, values()])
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
        if (kind === "login") {
            result["username"] = usernameField.text
            result["password"] = passwordField.text
            result["urls"] = urlField.text.trim()
        } else if (kind === "card") {
            result["card.holder"] = holderField.text
            result["card.number"] = numberField.text
            result["card.expiry"] = expiryField.text
            result["card.cvv"] = cvvField.text
            result["card.pin"] = pinField.text
            result["urls"] = urlField.text.trim()
        } else if (kind === "ssh") {
            result["ssh.public"] = publicKeyField.text.trim()
            result["ssh.private"] = privateKeyField.text.trim()
            result["ssh.passphrase"] = passphraseField.text
        }
        return result
    }

    function chooseKind(value) {
        if (!creating || kind === value || kinds.indexOf(value) < 0) {
            return
        }
        kind = value
        edited()
        Qt.callLater(function() { titleField.forceActiveFocus() })
    }

    function setPassword(value) {
        passwordField.text = value
        passwordField.forceActiveFocus()
    }

    function setTotp(value) {
        totpField.text = value
        syncTotpOptions()
        edited()
    }

    function reset() {
        originalPath = ""
        originalSnapshot = ""
        kind = "login"
        groupField.editText = rootGroupLabel
        groupField.creating = false
        groupField.touched = false
        for (const field of [titleField, usernameField, passwordField, totpField]) {
            field.clear()
        }
        for (const field of [urlField, holderField, numberField, expiryField, cvvField, pinField, publicKeyField, privateKeyField, passphraseField, notesField]) {
            field.text = ""
        }
        numberField.shown = false
        cvvField.shown = false
        pinField.shown = false
        passphraseField.shown = false
        showPassword = false
        showTotp = false
        showPrivateKey = false
        totpExpanded = false
        generatorExpanded = false
        totpOptions = false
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
        if (kind === "login") {
            fields.push(usernameField, passwordField, urlField.area)
        } else if (kind === "card") {
            fields.push(holderField, numberField.input, expiryField, cvvField.input, pinField.input, urlField.area)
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

    function submit() {
        if (groupField.creating) {
            groupField.finishNew(true)
        }
        if (busy || validationError || !titleField.text.trim()) {
            return
        }
        saveRequested({
            "originalPath": originalPath,
            "kind": kind,
            "group": normalizedGroup(),
            "title": titleField.text.trim(),
            "values": values(),
            "period": periodField.value,
            "digits": digitsField.value,
            "algorithm": algorithmField.currentText,
            "snapshot": originalSnapshot
        })
    }

    function generate() {
        if (kind !== "login") {
            return
        }
        showPassword = true
        generateRequested(Math.round(lengthField.value), lowerCheck.checked, upperCheck.checked,
                          digitsCheck.checked, specialCheck.checked, similarCheck.checked)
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
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: form.creating ? "New entry" : "Edit " + form.kindLabels[form.kind].toLowerCase()
            color: theme.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Rectangle {
            visible: form.creating
            implicitWidth: kindRow.implicitWidth + 6
            implicitHeight: 30
            radius: 9
            color: theme.base
            border.width: 1
            border.color: theme.mid

            Row {
                id: kindRow
                anchors.centerIn: parent
                spacing: 2

                Repeater {
                    model: form.kinds

                    Rectangle {
                        id: segment
                        required property string modelData
                        readonly property bool selected: form.kind === modelData
                        objectName: "entryKindButton:" + modelData
                        width: segmentLabel.implicitWidth + 20
                        height: 24
                        radius: 7
                        color: selected ? theme.highlight : segmentMouse.containsMouse ? theme.midlight : "transparent"

                        Label {
                            id: segmentLabel
                            anchors.centerIn: parent
                            text: form.kindLabels[segment.modelData]
                            color: segment.selected ? theme.highlightedText : theme.windowText
                            font.pixelSize: 11
                            font.weight: segment.selected ? Font.DemiBold : Font.Normal
                        }
                        MouseArea {
                            id: segmentMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            enabled: !form.busy
                            onClicked: form.chooseKind(segment.modelData)
                        }
                    }
                }
            }
        }
    }

    Flickable {
        id: formFlick
        objectName: "entryFormFlick"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(cards.implicitHeight, form.maxCardsHeight)
        contentHeight: cards.implicitHeight
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar {
            policy: formFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            width: 4
            contentItem: Rectangle { radius: 2; color: theme.mid }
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
            width: formFlick.width
            spacing: form.spacing

            Card {
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    Layout.topMargin: 10
                    Layout.bottomMargin: 10
                    spacing: 12

                    EntryIcon {
                        title: titleField.text || form.kindLabels[form.kind]
                        size: 40
                    }
                    PlainField {
                        id: titleField
                        objectName: "entryTitleField"
                        placeholderText: "Title"
                        font.pixelSize: 16
                        font.weight: Font.DemiBold
                    }
                }
                FieldRow {
                    label: "Group"

                    FocusScope {
                        id: groupField
                        objectName: "entryGroupField"
                        property string editText: form.rootGroupLabel
                        property bool creating: false
                        property bool touched: false
                        readonly property var chips: {
                            const options = form.groupOptions.map(name => ({ "name": name, "label": name }))
                            const typed = editText.trim()
                            if (typed && form.groupOptions.indexOf(typed) < 0) {
                                options.push({ "name": typed, "label": typed + " · new" })
                            }
                            return options
                        }
                        Layout.fillWidth: true
                        Layout.preferredHeight: 30
                        activeFocusOnTab: true
                        enabled: !form.busy
                        onEditTextChanged: form.edited()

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

                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: -2
                            radius: height / 2
                            color: "transparent"
                            border.width: 1
                            border.color: theme.highlight
                            visible: groupField.activeFocus && !groupField.creating
                        }
                        ChipStrip {
                            id: groupChoices
                            anchors.fill: parent
                            anchors.margins: 1
                            visible: !groupField.creating
                            prefix: "groupChoice"
                            model: groupField.chips
                            current: groupField.editText
                            extra: "+ New group"
                            background: theme.base
                            chipColor: theme.midlight
                            enabled: !form.busy
                            onPicked: name => {
                                groupField.editText = name
                                groupField.touched = true
                                groupField.forceActiveFocus()
                            }
                            onExtraPicked: groupField.startNew()
                        }
                        RowLayout {
                            anchors.fill: parent
                            visible: groupField.creating
                            spacing: 6

                            TextField {
                                id: newGroup
                                objectName: "newGroupField"
                                Layout.fillWidth: true
                                Layout.preferredHeight: 30
                                placeholderText: "New group name"
                                font.pixelSize: 12
                                color: theme.windowText
                                placeholderTextColor: theme.faint
                                selectionColor: theme.highlight
                                selectedTextColor: theme.highlightedText
                                leftPadding: 12
                                background: Rectangle {
                                    radius: height / 2
                                    color: theme.window
                                    border.width: newGroup.text.includes("/") ? 1 : 0
                                    border.color: form.dangerColor
                                }
                                ToolTip.visible: newGroup.text.includes("/")
                                ToolTip.text: "Group names cannot contain /"
                                Keys.onReturnPressed: groupField.finishNew(true)
                                Keys.onEnterPressed: groupField.finishNew(true)
                                Keys.onEscapePressed: groupField.finishNew(false)
                            }
                            OverlayButton {
                                objectName: "addNewGroupButton"
                                variant: "quiet"
                                text: "Add"
                                Layout.preferredHeight: 30
                                enabled: groupField.typedValid
                                onClicked: groupField.finishNew(true)
                            }
                            OverlayButton {
                                objectName: "cancelNewGroupButton"
                                variant: "quiet"
                                text: "Cancel"
                                Layout.preferredHeight: 30
                                onClicked: groupField.finishNew(false)
                            }
                        }
                    }
                }
            }

            Card {
                visible: form.kind === "login"

                FieldRow {
                    label: "Username"
                    first: true
                    PlainField { id: usernameField; objectName: "entryUsernameField"; placeholderText: "name or email" }
                }
                FieldRow {
                    label: "Password"
                    PlainField {
                        id: passwordField
                        objectName: "entryPasswordField"
                        placeholderText: "optional"
                        font.family: form.showPassword ? "monospace" : Qt.application.font.family
                        echoMode: form.showPassword ? TextInput.Normal : TextInput.Password
                    }
                    OverlayButton {
                        objectName: "passwordShowButton"
                        variant: "quiet"
                        implicitWidth: 52
                        implicitHeight: 28
                        fontSize: 11
                        text: form.showPassword ? "Hide" : "Show"
                        onClicked: form.showPassword = !form.showPassword
                    }
                    OverlayButton {
                        objectName: "generatePasswordButton"
                        variant: "quiet"
                        implicitHeight: 28
                        fontSize: 11
                        text: "Generate"
                        enabled: !form.busy && (lowerCheck.checked || upperCheck.checked || digitsCheck.checked || specialCheck.checked)
                        onClicked: form.generate()
                    }
                    OverlayButton {
                        objectName: "generatorSettingsButton"
                        variant: "quiet"
                        implicitHeight: 28
                        implicitWidth: 30
                        fontSize: 13
                        text: form.generatorExpanded ? "▴" : "▾"
                        onClicked: form.generatorExpanded = !form.generatorExpanded
                        ToolTip.visible: hovered
                        ToolTip.text: "Password rules"
                    }
                }
                Item {
                    id: generatorPanel
                    objectName: "generatorSettingsPanel"
                    visible: form.generatorExpanded
                    Layout.fillWidth: true
                    implicitHeight: visible ? generatorColumn.implicitHeight + 16 : 0

                    ColumnLayout {
                        id: generatorColumn
                        anchors.left: parent.left
                        anchors.leftMargin: 112
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        y: 4
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Slider {
                                id: lengthField
                                Layout.fillWidth: true
                                from: 8
                                to: 64
                                stepSize: 1
                                snapMode: Slider.SnapAlways
                                value: 24
                                enabled: !form.busy
                            }
                            Label {
                                text: Math.round(lengthField.value) + " characters"
                                color: theme.placeholderText
                                font.pixelSize: 10
                            }
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 6
                            Chip { id: lowerCheck; text: "abc" }
                            Chip { id: upperCheck; text: "ABC" }
                            Chip { id: digitsCheck; text: "123" }
                            Chip { id: specialCheck; text: "#&!" }
                            Chip { id: similarCheck; text: "No look-alikes" }
                        }
                    }
                }
            }

            Card {
                visible: form.kind === "card"

                FieldRow {
                    label: "Card holder"
                    first: true
                    PlainField { id: holderField; objectName: "entryCardHolderField"; placeholderText: "as printed on the card" }
                }
                FieldRow {
                    label: "Number"
                    SecretField { id: numberField; name: "entryCardNumberField" }
                }
                FieldRow {
                    label: "Expiry"
                    PlainField { id: expiryField; objectName: "entryCardExpiryField"; placeholderText: "MM/YY" }
                }
                FieldRow {
                    label: "CVV"
                    SecretField { id: cvvField; name: "entryCardCvvField" }
                }
                FieldRow {
                    label: "PIN"
                    SecretField { id: pinField; name: "entryCardPinField" }
                }
            }

            Card {
                visible: form.kind === "login" || form.kind === "card"

                FieldRow {
                    label: "Websites"
                    first: true
                    tall: true
                    LongField { id: urlField; name: "entryUrlField"; placeholder: "one website per line"; lines: 2 }
                }
            }

            Card {
                visible: form.kind === "ssh"

                FieldRow {
                    label: "Public key"
                    first: true
                    tall: true
                    LongField { id: publicKeyField; name: "entrySshPublicField"; placeholder: "ssh-ed25519 AAAA…"; lines: 2 }
                }
                FieldRow {
                    label: "Private key"
                    tall: form.showPrivateKey

                    LongField {
                        id: privateKeyField
                        name: "entrySshPrivateField"
                        visible: form.showPrivateKey
                        placeholder: "-----BEGIN OPENSSH PRIVATE KEY-----"
                        lines: 4
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: !form.showPrivateKey
                        text: privateKeyField.text ? "Hidden · " + privateKeyField.text.split("\n").length + " lines" : "Not set"
                        color: theme.faint
                        font.pixelSize: 12
                    }
                    OverlayButton {
                        objectName: "privateKeyShowButton"
                        variant: "quiet"
                        implicitHeight: 28
                        fontSize: 11
                        Layout.alignment: Qt.AlignTop
                        text: form.showPrivateKey ? "Hide" : privateKeyField.text ? "Show" : "Paste or type"
                        onClicked: {
                            form.showPrivateKey = !form.showPrivateKey
                            if (form.showPrivateKey) {
                                Qt.callLater(function() { privateKeyField.area.forceActiveFocus() })
                            }
                        }
                    }
                }
                FieldRow {
                    label: "Passphrase"
                    SecretField { id: passphraseField; name: "entrySshPassphraseField" }
                }
            }

            Card {
                FieldRow {
                    label: "Notes"
                    first: true
                    tall: true
                    LongField { id: notesField; name: "entryNotesField"; placeholder: form.kind === "note" ? "Write anything" : "optional"; lines: form.kind === "note" ? 7 : 2 }
                }
            }

            OverlayButton {
                objectName: "addTotpButton"
                visible: !form.totpVisible
                variant: "quiet"
                Layout.alignment: Qt.AlignLeft
                fontSize: 11
                text: "+  Add a one-time code"
                onClicked: {
                    form.totpExpanded = true
                    Qt.callLater(function() { totpField.forceActiveFocus() })
                }
            }

            Card {
                visible: form.totpVisible

                FieldRow {
                    label: "One-time code"
                    first: true

                    PlainField {
                        id: totpField
                        objectName: "entryTotpField"
                        placeholderText: "secret or otpauth:// link"
                        echoMode: form.showTotp ? TextInput.Normal : TextInput.Password
                        onTextChanged: {
                            if (activeFocus) {
                                form.syncTotpOptions()
                            }
                            form.edited()
                        }
                    }
                    OverlayButton {
                        objectName: "totpShowButton"
                        variant: "quiet"
                        implicitWidth: 52
                        implicitHeight: 28
                        fontSize: 11
                        text: form.showTotp ? "Hide" : "Show"
                        onClicked: form.showTotp = !form.showTotp
                    }
                    OverlayButton {
                        objectName: "entryTotpQrButton"
                        variant: "quiet"
                        icon.source: Qt.resolvedUrl("qr-code.png")
                        implicitHeight: 28
                        implicitWidth: 34
                        enabled: !form.busy
                        ToolTip.text: "Read a QR code from the screen"
                        ToolTip.visible: hovered
                        onClicked: form.totpCaptureRequested()
                    }
                }
                FieldRow {
                    label: "Settings"

                    Label {
                        Layout.fillWidth: true
                        visible: !form.totpOptions
                        text: periodField.value + " s · " + digitsField.value + " digits · " + algorithmField.currentText
                        color: theme.windowText
                        font.pixelSize: 12
                    }
                    SpinBox {
                        id: periodField
                        objectName: "entryTotpPeriod"
                        visible: form.totpOptions
                        from: 1
                        to: 300
                        value: 30
                        editable: true
                        enabled: !form.busy
                        Layout.fillWidth: true
                        Layout.preferredHeight: 30
                        font.pixelSize: 11
                        Keys.onEscapePressed: form.closeRequested()
                    }
                    SpinBox {
                        id: digitsField
                        objectName: "entryTotpDigits"
                        visible: form.totpOptions
                        from: 6
                        to: 8
                        value: 6
                        editable: true
                        enabled: !form.busy
                        Layout.preferredWidth: 110
                        Layout.preferredHeight: 30
                        font.pixelSize: 11
                        Keys.onEscapePressed: form.closeRequested()
                    }
                    ComboBox {
                        id: algorithmField
                        objectName: "entryTotpAlgorithm"
                        visible: form.totpOptions
                        model: ["SHA1", "SHA256", "SHA512"]
                        enabled: !form.busy
                        Layout.preferredWidth: 96
                        Layout.preferredHeight: 30
                        font.pixelSize: 11
                        Keys.onEscapePressed: form.closeRequested()
                    }
                    OverlayButton {
                        objectName: "totpOptionsButton"
                        variant: "quiet"
                        implicitHeight: 28
                        fontSize: 11
                        text: form.totpOptions ? "Done" : "Change"
                        onClicked: form.totpOptions = !form.totpOptions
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
        Layout.fillWidth: true
        Layout.topMargin: 2
        spacing: 8

        Label {
            Layout.fillWidth: true
            visible: form.validationError.length > 0 && form.validationError !== "Title is required"
            text: form.validationError
            wrapMode: Text.WordWrap
            color: form.dangerColor
            font.pixelSize: 11
        }
        Item { Layout.fillWidth: true; visible: !(form.validationError.length > 0 && form.validationError !== "Title is required") }
        OverlayButton {
            objectName: "laterButton"
            text: "Discard"
            onClicked: form.cancelRequested()
        }
        OverlayButton {
            objectName: "saveEntryButton"
            variant: "primary"
            text: form.creating ? "Add entry" : "Save"
            enabled: !form.busy && !form.validationError && titleField.text.trim().length > 0
            onClicked: form.submit()
        }
    }
}
