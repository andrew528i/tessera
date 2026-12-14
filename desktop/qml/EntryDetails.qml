import QtQuick
import QtQuick.Controls.Basic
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
    property int maxFieldsHeight: 360
    readonly property color dangerColor: palette.danger
    readonly property var kindLabels: ({ "login": "Login", "note": "Note", "card": "Card", "ssh": "SSH key" })
    spacing: 8

    signal editRequested()
    signal openRequested()
    signal websiteOpenRequested(string url)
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
        copyValue(totpCode, "Code copied for 15 seconds.", expiresAt, true)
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
            variant: "quiet"
            Layout.rightMargin: 6
            Layout.preferredWidth: 32
            Layout.preferredHeight: 28
            fontSize: 13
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
        Layout.preferredHeight: visible ? Math.min(fieldsColumn.implicitHeight, details.maxFieldsHeight) : 0
        radius: 10
        color: palette.base
        border.width: 1
        border.color: palette.mid

        Flickable {
            id: fieldsFlick
            anchors.fill: parent
            contentHeight: fieldsColumn.implicitHeight
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            ScrollBar.vertical: ScrollBar {
                policy: fieldsFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                width: 4
                contentItem: Rectangle { radius: 2; color: palette.mid }
            }

            ColumnLayout {
                id: fieldsColumn
                width: fieldsFlick.width
                spacing: 0

                Label {
                    visible: !details.fieldsLoaded
                    Layout.margins: 12
                    text: "Loading…"
                    color: palette.placeholderText
                    font.pixelSize: 11
                }

                Repeater {
                    model: details.fieldsLoaded ? details.fields : []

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
                            anchors.leftMargin: 12
                            anchors.right: parent.right
                            height: 1
                            color: palette.mid
                        }

                        RowLayout {
                            id: line
                            anchors.left: parent.left
                            anchors.leftMargin: 12
                            anchors.right: parent.right
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 4

                            Label {
                                text: row.modelData.label
                                Layout.preferredWidth: 96
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                elide: Text.ElideRight
                                color: palette.placeholderText
                                font.pixelSize: 11
                            }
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
                                color: palette.windowText
                                font.family: row.modelData.secret || row.modelData.name.startsWith("ssh.") ? "monospace" : Qt.application.font.family
                                font.pixelSize: 12
                            }
                            OverlayButton {
                                objectName: "detailsShowButton:" + row.modelData.name
                                visible: row.modelData.secret
                                variant: "quiet"
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                Layout.preferredWidth: 52
                                Layout.preferredHeight: 28
                                fontSize: 11
                                text: row.shown ? "Hide" : "Show"
                                onClicked: row.shown = !row.shown
                            }
                            OverlayButton {
                                objectName: "detailsWebsiteOpenButton:" + row.modelData.name
                                visible: row.modelData.name.startsWith("website:") && /^https?:\/\//i.test(row.modelData.value)
                                variant: "quiet"
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 28
                                fontSize: 13
                                text: "↗"
                                onClicked: details.websiteOpenRequested(row.modelData.value)
                                ToolTip.visible: hovered
                                ToolTip.text: "Open " + row.modelData.value
                            }
                            OverlayButton {
                                objectName: "detailsCopyButton:" + row.modelData.name
                                variant: "quiet"
                                Layout.alignment: row.modelData.multiline ? Qt.AlignTop : Qt.AlignVCenter
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 28
                                fontSize: 13
                                text: "⧉"
                                onClicked: details.copyField(row.modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: "Copy " + row.modelData.label.toLowerCase()
                            }
                        }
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
                            anchors.leftMargin: 12
                            anchors.right: parent.right
                            height: 1
                            color: palette.mid
                        }

                        RowLayout {
                            anchors.left: parent.left
                            anchors.leftMargin: 12
                            anchors.right: parent.right
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 4

                            Label {
                                text: file.index === 0 ? "Files" : ""
                                Layout.preferredWidth: 96
                                color: palette.placeholderText
                                font.pixelSize: 11
                            }
                            Label {
                                objectName: "detailsFile:" + file.modelData.name
                                Layout.fillWidth: true
                                text: file.modelData.name + "  ·  " + file.modelData.size
                                elide: Text.ElideMiddle
                                color: palette.windowText
                                font.pixelSize: 12
                            }
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        visible: !!details.entry.hasTotp
        Layout.fillWidth: true
        Layout.preferredHeight: visible ? totpColumn.implicitHeight + 24 : 0
        radius: 10
        color: palette.base
        border.width: 1
        border.color: palette.mid

        ColumnLayout {
            id: totpColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 12
            anchors.rightMargin: 6
            anchors.topMargin: 12
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                Label { text: "One-time code"; color: palette.placeholderText; font.pixelSize: 11 }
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
                    variant: "quiet"
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 28
                    fontSize: 13
                    text: "⧉"
                    enabled: !details.loading && details.totpCode.length > 0
                    onClicked: details.copyTotp()
                    ToolTip.visible: hovered
                    ToolTip.text: "Copy code"
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.rightMargin: 6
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
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            text: "Move this entry to the trash? It stays there for 30 days. Enter deletes, Esc keeps it."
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
