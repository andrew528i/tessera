import QtQuick

Item {
    id: scrollRoom
    required property Flickable flick
    property bool kept: false
    readonly property real space: kept ? theme.spaceXl : 0
    readonly property bool overflows: flick.contentHeight > flick.height
    readonly property bool fitsEasily: flick.contentHeight < flick.height - theme.fieldHeight * 2
    visible: false
    onOverflowsChanged: if (overflows) kept = true
    onFitsEasilyChanged: if (fitsEasily) kept = false
    Component.onCompleted: kept = overflows

    TesseraPalette { id: theme }
}
