import QtQuick

QtObject {
    property string mode: "system"
    property bool systemDark: false
    property bool reducedMotion: false
    property bool keyboard: true
    property real fontScale: 1
    readonly property bool dark: mode === "dark" || (mode === "system" && systemDark)
}
