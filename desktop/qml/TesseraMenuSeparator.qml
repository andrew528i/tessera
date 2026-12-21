import QtQuick
import QtQuick.Controls.Basic

MenuSeparator {
    id: separator
    readonly property TesseraPalette theme: TesseraPalette {}

    topPadding: theme.spaceXs
    bottomPadding: theme.spaceXs
    contentItem: Rectangle {
        implicitHeight: 1
        color: separator.theme.mid
    }
}
