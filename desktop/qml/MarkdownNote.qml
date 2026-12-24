import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: note
    property string label: ""
    property string badge: ""
    property string source: ""
    property bool secret: false
    property bool shown: false
    property bool embedded: false
    property var renderMarkdown: (text, link, code) => ({ "blocks": [], "links": [], "head": "", "plain": text, "tooLarge": false })
    readonly property bool visibleText: !secret || shown
    readonly property var document: source.length > 0 ? renderMarkdown(source, theme.highlight.toString(), theme.mid.toString()) : ({ "blocks": [], "links": [], "head": "", "plain": "", "tooLarge": false })
    property bool interactive: false
    signal copyRequested(string value, string label)
    signal linkRequested(var link)
    signal taskToggled(int line, bool done, string text)
    objectName: "detailsMarkdownNote"
    Layout.fillWidth: true
    implicitHeight: noteColumn.implicitHeight
    radius: theme.radiusL
    color: theme.base
    border.width: 1
    border.color: theme.mid

    TesseraPalette { id: theme }

    ColumnLayout {
        id: noteColumn
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceS
            Layout.topMargin: theme.spaceS
            spacing: theme.spaceXs

            Label {
                Layout.fillWidth: note.badge.length === 0
                text: note.label
                elide: Text.ElideRight
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
            Label {
                objectName: "noteBadge"
                visible: note.badge.length > 0
                Layout.fillWidth: true
                Layout.leftMargin: theme.spaceXs
                text: note.badge
                color: theme.highlight
                font.pixelSize: theme.fontCaption
                font.weight: Font.DemiBold
            }
            OverlayButton {
                objectName: "detailsMarkdownShow"
                visible: note.secret
                variant: "quiet"
                Layout.preferredWidth: theme.controlHeight
                Layout.preferredHeight: theme.controlHeight
                iconName: note.shown ? "eyeOff" : "eye"
                onClicked: note.shown = !note.shown
                hint: note.shown ? qsTr("Hide %1").arg(note.label) : qsTr("Show %1").arg(note.label)
            }
            OverlayButton {
                objectName: "detailsMarkdownCopyIcon"
                variant: "quiet"
                Layout.preferredWidth: theme.controlHeight
                Layout.preferredHeight: theme.controlHeight
                iconName: "copy"
                onClicked: note.copyRequested(note.document.plain, note.label)
                hint: qsTr("Copy %1").arg(note.label)
            }
        }

        Label {
            objectName: "detailsMarkdownMasked"
            visible: !note.visibleText
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            Layout.bottomMargin: theme.spaceXl
            text: "••••••••••"
            color: theme.windowText
            font.family: "monospace"
            font.pixelSize: note.embedded ? theme.fontBody : theme.fontSmall
        }

        MarkdownView {
            objectName: "detailsMarkdown"
            visible: note.visibleText && !note.document.tooLarge
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            Layout.bottomMargin: theme.spaceXl
            fontSize: note.embedded ? theme.fontBody : theme.fontSmall
            document: note.visibleText ? note.document : ({ "blocks": [], "links": [] })
            interactive: note.interactive && note.visibleText
            onLinkRequested: link => note.linkRequested(link)
            onTaskToggled: (line, done, text) => note.taskToggled(line, done, text)
        }

        Label {
            objectName: "detailsMarkdownHead"
            visible: note.visibleText && !!note.document.tooLarge
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            Layout.bottomMargin: theme.spaceL
            text: note.document.head || ""
            textFormat: Text.PlainText
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            color: theme.windowText
            font.pixelSize: note.embedded ? theme.fontBody : theme.fontSmall
        }

        Label {
            objectName: "detailsMarkdownTooLarge"
            visible: note.visibleText && !!note.document.tooLarge
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.rightMargin: theme.spaceXl
            Layout.bottomMargin: theme.spaceL
            text: qsTr("This note is too long to format and is shown as plain text.")
            wrapMode: Text.WordWrap
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceXl
            Layout.preferredHeight: 1
            color: theme.mid
        }

        Flow {
            Layout.fillWidth: true
            Layout.leftMargin: theme.spaceS
            Layout.rightMargin: theme.spaceS
            Layout.topMargin: theme.spaceXs
            Layout.bottomMargin: theme.spaceXs
            spacing: theme.spaceXs

            OverlayButton {
                objectName: "detailsMarkdownCopyText"
                variant: "quiet"
                compact: true
                text: qsTr("Copy text")
                onClicked: note.copyRequested(note.document.plain, note.label)
            }
            OverlayButton {
                objectName: "detailsMarkdownCopySource"
                variant: "quiet"
                compact: true
                text: qsTr("Copy Markdown")
                onClicked: note.copyRequested(note.source, note.label)
            }
        }
    }
}
