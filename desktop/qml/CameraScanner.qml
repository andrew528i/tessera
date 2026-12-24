import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: scanner
    required property var main
    property bool active: false
    property string instruction: ""
    property string problem: ""
    property int limit: 320
    readonly property var camera: main.camera
    readonly property bool live: camera.live === true && !camera.trouble
    signal scanned(string text)
    spacing: theme.spaceL

    function open(source) {
        problem = ""
        main.cameraOpening()
        main.api.openCamera(source || "")
    }

    onActiveChanged: active ? open("") : main.api.closeCamera()
    Component.onDestruction: if (active && main.api) main.api.closeCamera()

    TesseraPalette { id: theme }

    Connections {
        target: scanner.main
        enabled: scanner.active
        function onCameraCodeRead(text) { scanner.scanned(text) }
    }

    Label {
        objectName: "cameraInstruction"
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: scanner.instruction
        color: theme.placeholderText
        font.pixelSize: theme.fontBody
    }
    Rectangle {
        Layout.alignment: Qt.AlignHCenter
        Layout.preferredWidth: Math.min(scanner.width, Math.round(scanner.limit * 4 / 3))
        Layout.preferredHeight: Math.round(Layout.preferredWidth * 3 / 4)
        radius: theme.radiusL
        color: scanner.live ? "#000000" : theme.midlight
        border.width: 1
        border.color: theme.mid

        Loader {
            anchors.fill: parent
            anchors.margins: 1
            active: scanner.active && scanner.live
            source: "CameraPicture.qml"
        }
        Rectangle {
            visible: scanner.live
            anchors.centerIn: parent
            width: Math.round(parent.height * 0.76)
            height: width
            radius: theme.radiusL
            color: "transparent"
            border.width: 2
            border.color: theme.highlight
        }
        ColumnLayout {
            visible: !scanner.live
            anchors.centerIn: parent
            width: parent.width - 2 * theme.spaceHuge
            spacing: theme.spaceM
            TesseraBusyIndicator {
                visible: !scanner.camera.trouble
                running: visible
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
            }
            Label {
                objectName: "cameraState"
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: theme.windowText
                font.pixelSize: theme.fontSmall
                text: {
                    switch (scanner.camera.trouble || "") {
                    case "": return qsTr("Starting the camera…")
                    case "missing": return qsTr("No camera was found. Connect one and try again.")
                    case "refused": return qsTr("Tessera is not allowed to use the camera. Allow it in the privacy settings of your system and try again.")
                    case "busy": return qsTr("The camera gives no picture. Close other apps that use it, open its cover and try again.")
                    default: return qsTr("The camera could not be started. Try again.")
                    }
                }
            }
            OverlayButton {
                objectName: "cameraRetry"
                visible: !!scanner.camera.trouble
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("Try again")
                onClicked: scanner.open(cameraChoice.visible ? cameraChoice.currentValue : "")
            }
        }
    }
    Label {
        objectName: "cameraProblem"
        visible: text.length > 0
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: scanner.problem
        color: theme.danger
        font.pixelSize: theme.fontSmall
    }
    TesseraComboBox {
        id: cameraChoice
        objectName: "cameraChoice"
        visible: (scanner.camera.sources || []).length > 1
        Layout.alignment: Qt.AlignHCenter
        Layout.preferredWidth: Math.min(scanner.width, 280)
        Accessible.name: qsTr("Camera")
        model: scanner.camera.sources || []
        textRole: "name"
        valueRole: "id"
        currentIndex: Math.max(0, (scanner.camera.sources || []).findIndex(source => source.id === scanner.camera.current))
        onActivated: scanner.open(currentValue)
    }
}
