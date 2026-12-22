import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

AppDialog {
    id: dialog
    property string groupName: ""
    property int groupCount: 0
    property var targets: []
    property bool toTrash: false
    property string destination: ""
    signal confirmed(string name, bool trash, string destination)

    function openFor(name, count, options) {
        groupName = name
        groupCount = count
        targets = options || []
        toTrash = false
        destination = ""
        open()
    }

    preferredWidth: 440
    title: qsTr("Delete the group “%1”?").arg(dialog.groupName)
    titleObjectName: "groupDeleteTitle"
    acceptText: qsTr("Delete group")
    acceptVariant: "danger"
    rejectText: qsTr("Cancel")
    acceptObjectName: "groupDeleteConfirm"
    rejectObjectName: "groupDeleteCancel"
    onAccepted: dialog.confirmed(dialog.groupName, dialog.toTrash, dialog.destination)

    TesseraPalette { id: theme }

    ColumnLayout {
        objectName: "groupDeleteSheet"
        Layout.fillWidth: true
        spacing: theme.spaceL

        Label {
            objectName: "groupDeleteCount"
            Layout.fillWidth: true
            visible: dialog.groupCount > 0
            text: dialog.groupCount === 1 ? qsTr("It has 1 entry.") : qsTr("It has %1 entries.").arg(dialog.groupCount)
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            visible: dialog.groupCount > 0
            Layout.fillWidth: true
            spacing: theme.spaceS

            TesseraRadio {
                objectName: "groupDeleteMove"
                checked: !dialog.toTrash
                text: qsTr("Move them to another group")
                onClicked: dialog.toTrash = false
            }

            Flow {
                visible: !dialog.toTrash
                Layout.fillWidth: true
                Layout.leftMargin: theme.spaceHuge
                spacing: theme.spaceS
                OverlayButton {
                    objectName: "groupDeleteTarget:none"
                    text: qsTr("General")
                    variant: dialog.destination === "" ? "primary" : "normal"
                    onClicked: dialog.destination = ""
                }
                Repeater {
                    model: dialog.targets
                    OverlayButton {
                        required property string modelData
                        objectName: "groupDeleteTarget:" + modelData
                        text: modelData
                        variant: dialog.destination === modelData ? "primary" : "normal"
                        onClicked: dialog.destination = modelData
                    }
                }
            }

            TesseraRadio {
                objectName: "groupDeleteTrash"
                checked: dialog.toTrash
                text: qsTr("Move them to the trash")
                onClicked: dialog.toTrash = true
            }

            Label {
                visible: dialog.toTrash
                Layout.leftMargin: theme.spaceHuge
                text: qsTr("Restorable for 30 days")
                color: theme.placeholderText
                font.pixelSize: theme.fontCaption
            }
        }
    }
}
