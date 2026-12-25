import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Rectangle {
    id: note
    required property var main
    readonly property var firewall: main.listen.firewall || null
    objectName: "firewallNote"
    visible: firewall !== null
    implicitHeight: visible ? content.implicitHeight + 2 * theme.spaceXxl : 0
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: theme.mid

    TesseraPalette { id: theme }

    ColumnLayout {
        id: content
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: theme.spaceXxl
        spacing: theme.spaceM

        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Your other devices cannot reach this computer yet")
            color: theme.windowText
            font.pixelSize: theme.fontBody
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "firewallText"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: {
                const why = qsTr("Adding the device worked, but the firewall of this computer keeps other devices out, so changes from a phone do not arrive here.")
                if (!note.firewall) {
                    return why
                }
                if (note.firewall.system === "nixos") {
                    return why + " " + qsTr("Add this line to the NixOS configuration of this computer and rebuild it:")
                }
                if (note.firewall.command) {
                    return why + " " + qsTr("To let them in, run this once in a terminal:")
                }
                if (note.firewall.system === "windows") {
                    return why + " " + qsTr("To let them in, open Windows Security, choose Firewall & network protection, then Allow an app through firewall, and tick both boxes of Tessera.")
                }
                return why + " " + qsTr("To let them in, allow incoming TCP connections on port %1 in the settings of your firewall.").arg(note.firewall.port)
            }
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
        }
        Rectangle {
            visible: note.firewall !== null && !!note.firewall.command
            Layout.fillWidth: true
            implicitHeight: commandText.implicitHeight + 2 * theme.spaceL
            radius: theme.radiusS
            color: theme.midlight
            TextEdit {
                id: commandText
                objectName: "firewallCommand"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: theme.spaceL
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.WrapAnywhere
                text: note.firewall && note.firewall.command ? note.firewall.command.split(" && ").join(" &&\n") : ""
                color: theme.windowText
                selectionColor: theme.highlight
                selectedTextColor: theme.highlightedText
                font.family: "monospace"
                font.pixelSize: theme.fontSmall
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            OverlayButton {
                objectName: "firewallCopy"
                visible: note.firewall !== null && !!note.firewall.command
                compact: true
                iconName: "copy"
                text: confirmed ? qsTr("Copied") : qsTr("Copy")
                onClicked: {
                    note.main.api.copyValue(note.firewall.command, qsTr("Copied"), 0, false)
                    confirm()
                }
            }
            OverlayButton {
                objectName: "firewallDismiss"
                compact: true
                variant: "quiet"
                text: qsTr("Got it")
                onClicked: note.main.api.firewallSeen()
            }
        }
    }
}
