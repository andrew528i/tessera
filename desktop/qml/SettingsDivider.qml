import QtQuick
import QtQuick.Layouts

Rectangle {
    Layout.fillWidth: true
    Layout.leftMargin: theme.spaceXl
    Layout.rightMargin: theme.spaceXl
    Layout.preferredHeight: 1
    color: theme.mid

    TesseraPalette { id: theme }
}
