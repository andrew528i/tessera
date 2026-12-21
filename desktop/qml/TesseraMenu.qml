import QtQuick
import QtQuick.Controls.Basic

Menu {
    id: menu
    readonly property TesseraPalette theme: TesseraPalette {}

    padding: theme.spaceXs
    delegate: TesseraMenuItem {}

    background: Rectangle {
        implicitWidth: 220
        radius: menu.theme.radiusM
        color: menu.theme.base
        border.width: 1
        border.color: menu.theme.mid
    }
}
