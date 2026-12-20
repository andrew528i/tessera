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
    padding: 18
    width: Math.min(440, parent ? parent.width - 48 : 440)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round((parent.height - height) / 2) : 0
    header: null
    footer: null
    closePolicy: Popup.CloseOnEscape

    TesseraPalette { id: palette }

    Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.55)
    }

    background: Rectangle {
        radius: 12
        color: palette.window
        border.width: 1
        border.color: palette.mid
    }

    contentItem: ColumnLayout {
        objectName: "groupDeleteSheet"
        spacing: 10

        Label {
            objectName: "groupDeleteTitle"
            Layout.fillWidth: true
            text: qsTr("Delete the group “%1”?").arg(dialog.groupName)
            color: palette.windowText
            font.pixelSize: 17
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }

        Label {
            objectName: "groupDeleteCount"
            Layout.fillWidth: true
            visible: dialog.groupCount > 0
            text: dialog.groupCount === 1 ? qsTr("It has 1 entry.") : qsTr("It has %1 entries.").arg(dialog.groupCount)
            color: palette.placeholderText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            visible: dialog.groupCount > 0
            Layout.fillWidth: true
            spacing: 6

            TesseraRadio {
                objectName: "groupDeleteMove"
                checked: !dialog.toTrash
                text: qsTr("Move them to another group")
                onClicked: dialog.toTrash = false
            }

            Flow {
                visible: !dialog.toTrash
                Layout.fillWidth: true
                Layout.leftMargin: 24
                spacing: 6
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
                Layout.leftMargin: 24
                text: qsTr("Restorable for 30 days")
                color: palette.placeholderText
                font.pixelSize: 11
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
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
