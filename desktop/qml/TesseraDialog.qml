import QtQuick
import QtQuick.Controls.Basic

Dialog {
    id: dialog
    property int preferredWidth: theme.dialogWidth
    property real neededWidth: 0
    readonly property var surface: parent ? parent.Window.window : null
    readonly property rect area: surface && surface.dialogArea !== undefined ? surface.dialogArea : Qt.rect(0, 0, parent ? parent.width : 0, parent ? parent.height : 0)
    readonly property real areaRadius: surface && surface.dialogAreaRadius !== undefined ? surface.dialogAreaRadius : 0

    parent: Overlay.overlay
    modal: true
    padding: theme.dialogPadding
    width: Math.min(Math.max(preferredWidth, neededWidth), area.width - 2 * theme.spaceHuge)
    x: Math.round(area.x + (area.width - width) / 2)
    y: Math.round(area.y + Math.max(0, (area.height - height) / 2))
    header: null
    footer: null
    closePolicy: Popup.CloseOnEscape

    TesseraPalette { id: theme }

    Connections {
        target: dialog.surface
        ignoreUnknownSignals: true
        function onSecretsForgotten() { dialog.close() }
    }

    Overlay.modal: Item {
        Rectangle {
            objectName: "dialogScrim"
            x: dialog.area.x
            y: dialog.area.y
            width: dialog.area.width
            height: dialog.area.height
            radius: dialog.areaRadius
            color: theme.scrim
        }
    }

    background: Rectangle {
        radius: theme.radiusL
        color: theme.window
        border.width: 1
        border.color: theme.mid
    }
}
