import QtQuick
import QtQuick.Controls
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
    property bool confirmDelete: false
    property bool loading: false
    property bool ready: false
    property bool fieldsLoaded: false
    readonly property color dangerColor: "#c94f5d"
    readonly property var kindLabels: ({ "login": "Login", "note": "Note", "card": "Card", "ssh": "SSH key" })
    spacing: 8

    signal editRequested()
    signal openRequested()
    signal closeRequested()
    signal deleteRequested(string path)
    signal copyRequested(string value, string message, double validUntil, bool sensitive)
    signal refreshRequested()

    onEntryChanged: {
        confirmDelete = false
        expiresAt = 0
        rolloverRequested = false
        ready = false
        fieldsLoaded = false
    }

    function field(name) {
        return fields.find(item => item.name === name) || null
    }

    function primaryField() {
        return fields.find(item => item.secret) || field("notes")
    }

    function copyField(item) {
        if (item) {
            copyValue(item.value, item.label + " copied for 15 seconds.", 0, item.secret)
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
        copyValue(totpCode, "TOTP copied for 15 seconds.", expiresAt, true)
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

    TesseraPalette { id: palette }

    RowLayout {
        Layout.fillWidth: true
        spacing: 12

        EntryIcon {
            objectName: "detailsIcon"
            title: details.entry.title || ""
            source: details.icon
            size: 42
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Label {
                Layout.fillWidth: true
                text: details.entry.title || "Untitled"
                elide: Text.ElideRight
                color: palette.windowText
                font.pixelSize: 17
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "detailsKind"
                Layout.fillWidth: true
                text: [details.kindLabels[details.entry.kind] || "", details.entry.group || "General"].filter(part => part).join("  ·  ")
                elide: Text.ElideRight
                color: palette.placeholderText
                font.pixelSize: 11
            }
        }
        OverlayButton {
            objectName: "detailsTitleCopyButton"
            Layout.preferredWidth: 32
            Layout.preferredHeight: 26
            fontSize: 12
            text: "⧉"
            enabled: !!details.entry.title
            onClicked: details.copyValue(details.entry.title, "Title copied for 15 seconds.")
            ToolTip.visible: hovered
            ToolTip.text: "Copy title"
        }
    }

    Rectangle {
        visible: !details.fieldsLoaded || details.fields.length > 0 || details.attachments.length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? fieldsColumn.implicitHeight + 20 : 0
        radius: 6
        color: palette.base
        border.width: 1
        border.color: palette.mid

        ColumnLayout {
            id: fieldsColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 8

            Label {
                visible: !details.fieldsLoaded
                text: "Loading…"
                color: palette.placeholderText
                font.pixelSize: 11
            }

            Repeater {
                model: details.fieldsLoaded ? details.fields : []

                RowLayout {
                    id: row
                    required property var modelData
                    property bool shown: false
                    objectName: "detailsField:" + modelData.name
                    Layout.fillWidth: true
                    spacing: 6

                    Label {
                        text: row.modelData.label
                        Layout.preferredWidth: 82
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 5
                        elide: Text.ElideRight
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                    Label {
                        objectName: "detailsValue:" + row.modelData.name
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 5
                        Layout.maximumHeight: row.modelData.multiline ? 120 : implicitHeight
                        clip: true
                        text: row.modelData.secret && !row.shown ? "••••••••••" : row.modelData.value
                        textFormat: Text.PlainText
                        wrapMode: row.modelData.multiline ? Text.WrapAnywhere : Text.NoWrap
                        elide: row.modelData.multiline ? Text.ElideNone : Text.ElideRight
                        color: palette.windowText
                        font.family: row.modelData.secret || row.modelData.name.startsWith("ssh.") ? "monospace" : Qt.application.font.family
                        font.pixelSize: 11
                    }
                    OverlayButton {
                        objectName: "detailsShowButton:" + row.modelData.name
                        visible: row.modelData.secret
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 58
                        Layout.preferredHeight: 26
                        fontSize: 9
                        text: row.shown ? "Hide" : "Show"
                        onClicked: row.shown = !row.shown
                    }
                    OverlayButton {
                        objectName: "detailsCopyButton:" + row.modelData.name
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 26
                        fontSize: 12
                        text: "⧉"
                        onClicked: details.copyField(row.modelData)
                        ToolTip.visible: hovered
                        ToolTip.text: "Copy " + row.modelData.label.toLowerCase()
                    }
                }
            }

            Repeater {
                model: details.fieldsLoaded ? details.attachments : []

                RowLayout {
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    Label {
                        text: index === 0 ? "Files" : ""
                        Layout.preferredWidth: 82
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                    Label {
                        objectName: "detailsFile:" + modelData.name
                        Layout.fillWidth: true
                        text: modelData.name + "  ·  " + modelData.size
                        elide: Text.ElideMiddle
                        color: palette.windowText
                        font.pixelSize: 11
                    }
                }
            }
        }
    }

    Rectangle {
        visible: !!details.entry.hasTotp
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? totpColumn.implicitHeight + 20 : 0
        radius: 6
        color: palette.base
        border.width: 1
        border.color: palette.mid

        ColumnLayout {
            id: totpColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 7

            RowLayout {
                Layout.fillWidth: true
                Label { text: "TOTP"; color: palette.placeholderText; font.pixelSize: 10 }
                Item { Layout.fillWidth: true }
                Label {
                    text: details.loading ? "······" : details.totpCode
                    color: palette.highlight
                    font.family: "monospace"
                    font.pixelSize: 22
                    font.weight: Font.DemiBold
                }
                Item { Layout.fillWidth: true }
                Label {
                    text: details.remaining + "s"
                    color: palette.placeholderText
                    font.pixelSize: 10
                }
                OverlayButton {
                    objectName: "detailsTotpCopyButton"
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 26
                    fontSize: 12
                    text: "⧉"
                    enabled: !details.loading && details.totpCode.length > 0
                    onClicked: details.copyTotp()
                    ToolTip.visible: hovered
                    ToolTip.text: "Copy TOTP"
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 3
                radius: 2
                color: Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.16)

                Rectangle {
                    width: parent.width * details.remaining / details.totpPeriod
                    height: parent.height
                    radius: 2
                    color: palette.highlight
                }
            }
        }
    }

    ColumnLayout {
        visible: details.confirmDelete
        Layout.fillWidth: true
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: "Move this entry to the trash? It stays there for 30 days."
            wrapMode: Text.WordWrap
            color: palette.windowText
            font.pixelSize: 11
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            OverlayButton {
                objectName: "cancelDeleteEntryButton"
                text: "Cancel"
                onClicked: details.confirmDelete = false
            }
            OverlayButton {
                objectName: "confirmDeleteEntryButton"
                variant: "danger"
                text: "Delete entry"
                onClicked: details.deleteRequested(details.entry.path)
            }
        }
    }

    RowLayout {
        visible: !details.confirmDelete
        Layout.fillWidth: true
        Layout.topMargin: 0

        OverlayButton {
            objectName: "detailsBackButton"
            text: "←"
            Layout.preferredWidth: 40
            onClicked: details.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: "Back"
        }
        Item { Layout.fillWidth: true }
        OverlayButton { objectName: "detailsOpenButton"; text: "Open URL"; visible: !!details.entry.url; onClicked: details.openRequested() }
        OverlayButton { objectName: "detailsEditButton"; text: "Edit"; enabled: details.fieldsLoaded; onClicked: details.editRequested() }
        OverlayButton {
            objectName: "detailsDeleteButton"
            variant: "danger"
            text: "Delete"
            onClicked: details.confirmDelete = true
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: details.visible && !!details.entry.hasTotp
        onTriggered: details.updateRemaining()
    }
}
