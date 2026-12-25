import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Label {
    id: note
    required property var main
    readonly property string permission: main.listen.permission || ""
    readonly property string sentence: permission === "blocked" ? qsTr("Windows keeps other devices away from Tessera. Open Windows Security, choose Firewall & network protection, then Allow an app through firewall, and tick both boxes of Tessera.")
        : permission === "asks" ? qsTr("Windows may ask whether Tessera may use the network. Press Allow, so that your other device can reach this computer.") : ""
    objectName: "networkNote"
    visible: sentence.length > 0
    Layout.fillWidth: true
    wrapMode: Text.WordWrap
    text: sentence
    color: permission === "blocked" ? theme.warningText : theme.placeholderText
    font.pixelSize: theme.fontSmall

    TesseraPalette { id: theme }
    Timer { interval: 2000; repeat: true; running: note.visible && note.main.visible; onTriggered: note.main.api.loadListen() }
}
