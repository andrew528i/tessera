import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Versions.js" as Versions

ColumnLayout {
    id: history
    property var versions: null
    property var nowChanges: null
    property bool markdownNotes: false
    property var renderMarkdown: (text, link, code) => ({ "blocks": [], "links": [], "head": "", "plain": text, "tooLarge": false })
    property string error: ""
    property string entryTitle: ""
    property var dateLocale: Qt.locale()
    property bool embedded: true
    property real maxListHeight: 0
    property string openVersion: ""
    property var shortcuts: ({})
    property var versionKey: version => Versions.key(version)
    readonly property real listHeight: Math.min(historyList.contentHeight, maxListHeight)

    signal backRequested()
    signal versionRequested(var version)
    signal copyRequested(string value, string message, bool sensitive)
    signal restoreRequested(var version, string entryTitle, string when)
    signal retryRequested()
    signal linkOpenRequested(string url)

    spacing: embedded ? theme.spaceM : theme.spaceXxl

    function versionDate(at) {
        return new Date(at).toLocaleString(dateLocale, "d MMM yyyy, HH:mm:ss")
    }

    function versionTitle(at) {
        return qsTr("Until %1").arg(versionDate(at))
    }

    function changeOf(version, name) {
        const found = (version.changes || []).find(change => change.name === name)
        return found ? found.kind : ""
    }

    function labelsOf(version, kind) {
        return (version.changes || []).filter(change => change.kind === kind).map(change => change.label)
    }

    function hasChanges(changes) {
        return !!changes && changes.length > 0
    }

    function changeSummary(changes) {
        if (!changes) {
            return qsTr("Oldest saved version")
        }
        if (changes.length === 0) {
            return qsTr("No visible changes")
        }
        const named = kind => changes.filter(change => change.kind === kind).map(change => change.label)
        const parts = []
        if (named("changed").length > 0) {
            parts.push(qsTr("Changed: %1").arg(named("changed").join(", ")))
        }
        if (named("added").length > 0) {
            parts.push(qsTr("Added: %1").arg(named("added").join(", ")))
        }
        if (named("removed").length > 0) {
            parts.push(qsTr("Removed: %1").arg(named("removed").join(", ")))
        }
        return parts.join("  ·  ")
    }

    function closeOpenVersion() {
        if (openVersion.length === 0) {
            return false
        }
        openVersion = ""
        return true
    }

    function reloaded() {
        const open = (versions || []).find(version => versionKey(version.version) === openVersion)
        if (!open) {
            openVersion = ""
        } else if (open.loaded === false) {
            versionRequested(open.version)
        }
    }

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceL

        OverlayButton {
            objectName: history.embedded ? "detailsTab" : "historyBack"
            iconName: "back"
            Layout.preferredWidth: 40
            onClicked: history.backRequested()
            hint: qsTr("Back")
            shortcut: history.shortcuts.back || ""
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("Earlier versions")
                elide: Text.ElideRight
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "historyEntryTitle"
                Layout.fillWidth: true
                text: history.entryTitle
                elide: Text.ElideRight
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
        }
    }

    Label {
        visible: (!history.versions && history.error.length === 0) || (!!history.versions && history.versions.length > 0)
        Layout.fillWidth: true
        text: !history.versions ? qsTr("Loading history…") : qsTr("Click a version to see what it held. Fields changed by that save are marked.")
        wrapMode: Text.WordWrap
        color: theme.placeholderText
        font.pixelSize: theme.fontSmall
    }

    ScrollRoom { id: historyRoom; flick: historyList }

    ListView {
        id: historyList
        objectName: "historyList"
        visible: !!history.versions && history.versions.length > 0
        Layout.fillWidth: true
        Layout.fillHeight: history.embedded
        Layout.preferredHeight: history.embedded ? -1 : history.listHeight
        clip: true
        spacing: history.embedded ? theme.cardGap : theme.spaceM
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        ScrollBar.vertical: TesseraScrollBar {}
        model: history.versions || []
        header: Item {
            width: historyList.width - historyRoom.space
            height: nowCard.implicitHeight + historyList.spacing

            Rectangle {
                id: nowCard
                objectName: "versionNow"
                width: parent.width
                implicitHeight: nowColumn.implicitHeight + 2 * theme.spaceXl
                height: implicitHeight
                radius: theme.radiusL
                color: theme.base
                border.width: 1
                border.color: theme.mid
                Accessible.role: Accessible.StaticText
                Accessible.name: nowTitle.text + ". " + nowSummary.text

                ColumnLayout {
                    id: nowColumn
                    anchors.left: parent.left
                    anchors.leftMargin: theme.spaceXl
                    anchors.right: parent.right
                    anchors.rightMargin: theme.spaceXl
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: theme.spaceXxs

                    Label {
                        id: nowTitle
                        Layout.fillWidth: true
                        text: qsTr("Now")
                        color: theme.windowText
                        font.pixelSize: theme.fontBody
                        font.weight: Font.DemiBold
                    }
                    Label {
                        id: nowSummary
                        objectName: "versionNowSummary"
                        Layout.fillWidth: true
                        text: history.changeSummary(history.nowChanges)
                        wrapMode: Text.WordWrap
                        color: history.hasChanges(history.nowChanges) ? theme.highlight : theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }
                }
            }
        }
        delegate: Rectangle {
            id: versionCard
            required property var modelData
            required property int index
            readonly property string key: history.versionKey(modelData.version)
            readonly property bool open: history.openVersion === key
            readonly property bool pending: modelData.loaded === false
            readonly property string loadError: modelData.loadError || ""
            readonly property bool changed: modelData.differs.length > 0
            readonly property string summary: history.changeSummary(modelData.changes)
            readonly property var removed: history.labelsOf(modelData, "removed")
            property bool opened: false
            onOpenChanged: if (open) opened = true
            width: historyList.width - historyRoom.space
            height: versionColumn.implicitHeight
            radius: theme.radiusL
            color: theme.base
            border.width: 1
            border.color: theme.mid

            ColumnLayout {
                id: versionColumn
                anchors.left: parent.left
                anchors.right: parent.right
                spacing: 0

                AbstractButton {
                    id: versionHeader
                    objectName: "version:" + versionCard.index
                    Layout.fillWidth: true
                    implicitHeight: headerRow.implicitHeight + 2 * theme.spaceXl
                    hoverEnabled: true
                    focusPolicy: Qt.StrongFocus
                    Accessible.role: Accessible.Button
                    Accessible.name: history.versionTitle(versionCard.modelData.at)
                    Accessible.description: [versionSummary.text, versionDiffers.text].filter(text => text.length > 0).join(". ")
                    Keys.onReturnPressed: clicked()
                    Keys.onEnterPressed: clicked()
                    onClicked: {
                        const opening = !versionCard.open
                        history.openVersion = opening ? versionCard.key : ""
                        if (opening && versionCard.pending) {
                            history.versionRequested(versionCard.modelData.version)
                        }
                    }

                    background: Rectangle {
                        radius: theme.radiusL
                        color: versionHeader.hovered ? theme.midlight : "transparent"
                        border.width: versionHeader.activeFocus && theme.keyboard ? 1 : 0
                        border.color: theme.highlight
                    }
                    contentItem: Item {
                        implicitHeight: headerRow.implicitHeight

                        RowLayout {
                            id: headerRow
                            anchors.left: parent.left
                            anchors.leftMargin: theme.spaceXl
                            anchors.right: parent.right
                            anchors.rightMargin: theme.spaceXl
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: theme.spaceM

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: theme.spaceXxs

                                Label {
                                    objectName: "versionDate:" + versionCard.index
                                    Layout.fillWidth: true
                                    text: history.versionTitle(versionCard.modelData.at)
                                    elide: Text.ElideRight
                                    color: theme.windowText
                                    font.pixelSize: theme.fontBody
                                    font.weight: Font.DemiBold
                                }
                                Label {
                                    id: versionSummary
                                    objectName: "versionSummary:" + versionCard.index
                                    Layout.fillWidth: true
                                    text: versionCard.summary
                                    wrapMode: Text.WordWrap
                                    color: history.hasChanges(versionCard.modelData.changes) ? theme.highlight : theme.placeholderText
                                    font.pixelSize: theme.fontSmall
                                }
                                Label {
                                    id: versionDiffers
                                    objectName: "versionDiffers:" + versionCard.index
                                    Layout.fillWidth: true
                                    text: versionCard.changed ? qsTr("Different from now: %1").arg(versionCard.modelData.differs.join(", ")) : qsTr("Same as now")
                                    wrapMode: Text.WordWrap
                                    color: theme.placeholderText
                                    font.pixelSize: theme.fontCaption
                                }
                            }
                            Icon {
                                name: versionCard.open ? "chevronDown" : "chevronRight"
                                color: theme.placeholderText
                            }
                        }
                    }
                }

                Label {
                    objectName: "versionLoading:" + versionCard.index
                    visible: versionCard.open && versionCard.pending && versionCard.loadError.length === 0
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXl
                    text: qsTr("Loading…")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }

                RowLayout {
                    objectName: "versionError:" + versionCard.index
                    visible: versionCard.open && versionCard.pending && versionCard.loadError.length > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceM
                    Layout.bottomMargin: theme.spaceM
                    spacing: theme.spaceM

                    Label {
                        Layout.fillWidth: true
                        text: versionCard.loadError
                        wrapMode: Text.WordWrap
                        color: theme.danger
                        font.pixelSize: theme.fontSmall
                    }
                    OverlayButton {
                        objectName: "versionRetry:" + versionCard.index
                        variant: "quiet"
                        text: qsTr("Try again")
                        onClicked: history.versionRequested(versionCard.modelData.version)
                    }
                }

                Reveal {
                    objectName: "versionBody:" + versionCard.index
                    open: versionCard.open && !versionCard.pending

                    ColumnLayout {
                        spacing: 0

                        Repeater {
                            model: versionCard.opened && !versionCard.pending ? versionCard.modelData.fields : []

                            Item {
                                id: versionField
                                required property var modelData
                                property bool shown: false
                                readonly property string change: history.changeOf(versionCard.modelData, modelData.name)
                                readonly property bool formatted: history.markdownNotes && modelData.name === "notes" && (modelData.value || "").trim().length > 0
                                objectName: "versionField:" + modelData.name
                                Layout.fillWidth: true
                                implicitHeight: formatted ? versionNote.implicitHeight + 2 * theme.spaceS : versionLine.implicitHeight + 2 * theme.spaceL

                                MarkdownNote {
                                    id: versionNote
                                    objectName: "versionNote"
                                    visible: versionField.formatted
                                    anchors.left: parent.left
                                    anchors.leftMargin: theme.spaceS
                                    anchors.right: parent.right
                                    anchors.rightMargin: theme.spaceS
                                    anchors.verticalCenter: parent.verticalCenter
                                    label: versionField.modelData.label
                                    badge: versionField.change.length === 0 ? "" : versionField.change === "added" ? qsTr("Added") : qsTr("Changed")
                                    source: versionField.formatted ? versionField.modelData.value : ""
                                    secret: versionField.modelData.secret
                                    renderMarkdown: history.renderMarkdown
                                    interactive: false
                                    color: versionField.change.length > 0 ? theme.changeTint : theme.base
                                    onCopyRequested: (value, label) => history.copyRequested(value, qsTr("%1 copied for 15 seconds.").arg(label), versionField.modelData.secret)
                                    onLinkRequested: link => versionLink.show(link)
                                }

                                Rectangle {
                                    objectName: "versionChangeTint:" + versionField.modelData.name
                                    visible: versionField.change.length > 0 && !versionField.formatted
                                    anchors.fill: parent
                                    anchors.leftMargin: theme.spaceXs
                                    anchors.rightMargin: theme.spaceXs
                                    anchors.topMargin: 2
                                    anchors.bottomMargin: 2
                                    radius: theme.radiusM
                                    color: theme.changeTint
                                }
                                Rectangle {
                                    anchors.left: parent.left
                                    anchors.leftMargin: theme.spaceXl
                                    anchors.right: parent.right
                                    height: 1
                                    color: theme.mid
                                }

                                RowLayout {
                                    id: versionLine
                                    visible: !versionField.formatted
                                    anchors.left: parent.left
                                    anchors.leftMargin: theme.spaceXl
                                    anchors.right: parent.right
                                    anchors.rightMargin: theme.spaceS
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: theme.spaceXs

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: theme.spaceXxs

                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: theme.spaceS

                                            Label {
                                                objectName: "versionLabel:" + versionField.modelData.name
                                                Layout.fillWidth: versionField.change.length === 0
                                                text: versionField.modelData.label
                                                elide: Text.ElideRight
                                                color: theme.placeholderText
                                                font.pixelSize: theme.fontCaption
                                            }
                                            Label {
                                                objectName: "versionChange:" + versionField.modelData.name
                                                visible: versionField.change.length > 0
                                                Layout.fillWidth: true
                                                text: versionField.change === "added" ? qsTr("Added") : qsTr("Changed")
                                                color: theme.highlight
                                                font.pixelSize: theme.fontCaption
                                                font.weight: Font.DemiBold
                                            }
                                        }
                                        Label {
                                            objectName: "versionValue:" + versionField.modelData.name
                                            Layout.fillWidth: true
                                            text: versionField.modelData.secret && !versionField.shown ? versionField.modelData.masked : versionField.modelData.shown.length > 0 ? versionField.modelData.shown : qsTr("Not set")
                                            textFormat: Text.PlainText
                                            wrapMode: versionField.modelData.multiline ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
                                            elide: versionField.modelData.multiline ? Text.ElideNone : Text.ElideRight
                                            color: theme.windowText
                                            font.family: versionField.modelData.secret ? "monospace" : Qt.application.font.family
                                            font.pixelSize: theme.fontBody
                                        }
                                    }
                                    OverlayButton {
                                        objectName: "versionShow:" + versionField.modelData.name
                                        visible: versionField.modelData.secret
                                        variant: "quiet"
                                        Layout.preferredWidth: theme.controlHeight
                                        iconName: versionField.shown ? "eyeOff" : "eye"
                                        onClicked: versionField.shown = !versionField.shown
                                        hint: versionField.shown ? qsTr("Hide %1").arg(versionField.modelData.label) : qsTr("Show %1").arg(versionField.modelData.label)
                                    }
                                    OverlayButton {
                                        id: versionCopy
                                        objectName: "versionCopy:" + versionField.modelData.name
                                        variant: "quiet"
                                        Layout.preferredWidth: theme.controlHeight
                                        iconName: "copy"
                                        onClicked: {
                                            history.copyRequested(versionField.modelData.value, qsTr("%1 copied for 15 seconds.").arg(versionField.modelData.label), versionField.modelData.secret)
                                            versionCopy.confirm()
                                        }
                                        hint: qsTr("Copy %1").arg(versionField.modelData.label)
                                    }
                                }
                            }
                        }

                        Label {
                            objectName: "versionRemoved:" + versionCard.index
                            visible: versionCard.removed.length > 0
                            Layout.fillWidth: true
                            Layout.leftMargin: theme.spaceXl
                            Layout.rightMargin: theme.spaceXl
                            Layout.topMargin: theme.spaceM
                            Layout.bottomMargin: theme.spaceXs
                            text: qsTr("Removed: %1").arg(versionCard.removed.join(", "))
                            wrapMode: Text.WordWrap
                            color: theme.placeholderText
                            font.pixelSize: theme.fontSmall
                        }

                        Rectangle {
                            visible: versionCard.changed
                            Layout.fillWidth: true
                            Layout.leftMargin: theme.spaceXl
                            Layout.topMargin: theme.spaceXs
                            Layout.preferredHeight: 1
                            color: theme.mid
                        }
                        OverlayButton {
                            objectName: "restoreVersion:" + versionCard.modelData.version.m
                            visible: versionCard.changed
                            Layout.margins: theme.spaceM
                            Layout.leftMargin: theme.spaceXl - leftPadding
                            variant: "quiet"
                            iconName: "history"
                            text: qsTr("Restore this version")
                            onClicked: history.restoreRequested(versionCard.modelData.version, (versionCard.modelData.fields.find(field => field.name === "title") || { "value": history.entryTitle }).value, history.versionDate(versionCard.modelData.at))
                        }
                    }
                }
            }
        }
    }

    EmptyState {
        objectName: "historyEmpty"
        visible: !!history.versions && history.versions.length === 0
        Layout.fillWidth: true
        Layout.fillHeight: history.embedded
        title: qsTr("No earlier versions yet")
        text: qsTr("When you change this entry, the values it had before are kept here.")
    }
    EmptyState {
        objectName: "historyErrorState"
        visible: !history.versions && history.error.length > 0
        Layout.fillWidth: true
        Layout.fillHeight: history.embedded
        title: qsTr("Could not load")
        text: history.error
        actionText: qsTr("Try again")
        actionObjectName: "historyRetryButton"
        onActionTriggered: history.retryRequested()
    }
    Item {
        visible: history.embedded && !history.versions && history.error.length === 0
        Layout.fillHeight: true
    }

    MarkdownLinkDialog {
        id: versionLink
        objectName: "versionLinkDialog"
        onOpenRequested: target => history.linkOpenRequested(target)
        onCopyRequested: target => history.copyRequested(target, qsTr("%1 copied for 15 seconds.").arg(qsTr("Link")), false)
    }
}
