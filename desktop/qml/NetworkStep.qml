import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: step
    required property var main
    property int buttonHeight: theme.controlHeight
    signal understood()
    Layout.fillWidth: true
    spacing: theme.spaceXl

    TesseraPalette { id: theme }

    NetworkNote {
        main: step.main
        objectName: "networkStepNote"
        color: theme.windowText
        font.pixelSize: theme.fontBody
    }
    OverlayButton {
        objectName: "networkStepContinue"
        variant: "primary"
        Layout.fillWidth: true
        Layout.preferredHeight: step.buttonHeight
        text: qsTr("Continue")
        onClicked: step.understood()
    }
}
