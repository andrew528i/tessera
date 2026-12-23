import QtQuick

QtObject {
    property string mode: "system"
    property bool systemDark: false
    property bool reducedMotion: false
    readonly property bool dark: mode === "dark" || (mode === "system" && systemDark)
}
