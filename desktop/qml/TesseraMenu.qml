import QtQuick
import QtQuick.Controls.Basic

Menu {
    id: menu
    readonly property TesseraPalette theme: TesseraPalette {}

    padding: theme.spaceXs
    readonly property var surface: parent ? parent.Window.window : null
    topMargin: theme.spaceS
    bottomMargin: theme.spaceS + (surface && surface.dialogArea !== undefined ? surface.height - surface.dialogArea.y - surface.dialogArea.height : 0)
    delegate: TesseraMenuItem {}
    readonly property Connections lockWatch: Connections {
        target: menu.surface
        ignoreUnknownSignals: true
        function onSecretsForgotten() { menu.close() }
    }

    background: Rectangle {
        implicitWidth: 220
        radius: menu.theme.radiusM
        color: menu.theme.base
        border.width: 1
        border.color: menu.theme.mid
    }
}
