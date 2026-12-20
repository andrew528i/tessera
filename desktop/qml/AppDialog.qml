import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: control
    property string message: ""
    property string acceptText: ""
    property string rejectText: ""
    property string messageObjectName: ""
    property string acceptObjectName: "dialogAccept"
    property string rejectObjectName: "dialogReject"
    property string acceptVariant: "primary"

    parent: Overlay.overlay
    modal: true
    padding: 18
    width: Math.min(420, parent ? parent.width - 48 : 420)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round((parent.height - height) / 2) : 0
    header: null
    footer: null
    closePolicy: Popup.CloseOnEscape

    TesseraPalette { id: theme }

    Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.55)
    }

    background: Rectangle {
        radius: 12
        color: theme.window
        border.width: 1
        border.color: theme.mid
    }

    contentItem: ColumnLayout {
        spacing: 10

        Label {
            Layout.fillWidth: true
            text: control.title
            color: theme.windowText
            font.pixelSize: 17
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }

        Label {
            objectName: control.messageObjectName
            Layout.fillWidth: true
            visible: text.length > 0
            text: control.message
            color: theme.windowText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Item { Layout.fillWidth: true; Layout.minimumWidth: 0 }
            OverlayButton {
                objectName: control.rejectObjectName
                text: control.rejectText
                onClicked: control.reject()
            }
            OverlayButton {
                objectName: control.acceptObjectName
                variant: control.acceptVariant
                text: control.acceptText
                onClicked: control.accept()
            }
        }
    }
}
