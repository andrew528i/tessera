import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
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

    parent: Overlay.overlay
    modal: true
    padding: theme.dialogPadding
    width: Math.min(440, parent ? parent.width - 48 : 440)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round((parent.height - height) / 2) : 0
    header: null
    footer: null
    closePolicy: Popup.CloseOnEscape

    TesseraPalette { id: theme }

    Overlay.modal: Rectangle {
        color: theme.scrim
    }

    background: Rectangle {
        radius: theme.radiusL
        color: theme.window
        border.width: 1
        border.color: theme.mid
    }

    contentItem: ColumnLayout {
        objectName: "groupDeleteSheet"
        spacing: theme.spaceL

        Label {
            objectName: "groupDeleteTitle"
            Layout.fillWidth: true
            text: qsTr("Delete the group “%1”?").arg(dialog.groupName)
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }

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

        RowLayout {
            Layout.fillWidth: true
            spacing: theme.spaceM
            Item { Layout.fillWidth: true }
            OverlayButton {
                objectName: "groupDeleteCancel"
                text: qsTr("Cancel")
                onClicked: dialog.reject()
            }
            OverlayButton {
                objectName: "groupDeleteConfirm"
                variant: "danger"
                text: qsTr("Delete group")
                onClicked: {
                    dialog.confirmed(dialog.groupName, dialog.toTrash, dialog.destination)
                    dialog.accept()
                }
            }
        }
    }
}
