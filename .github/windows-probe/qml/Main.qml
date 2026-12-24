import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import dev.panzer.tessera.probe

ApplicationWindow {
    visible: true
    width: 320
    height: 200

    Probe { id: probe }

    ColumnLayout {
        anchors.fill: parent
        Label { text: "Tessera" }
        Button { text: "OK" }
    }

    Timer {
        interval: 500
        running: true
        onTriggered: Qt.exit(probe.answer("does Rust answer QML on Windows?") === "yes" ? 0 : 1)
    }
}
