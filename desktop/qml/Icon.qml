import QtQuick
import QtQuick.Window
import "Icons.js" as Icons

Item {
    id: icon
    property string name: ""
    property color color: "black"
    property real size: 16
    readonly property bool known: Icons.paths[name] !== undefined

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    Image {
        objectName: "iconImage"
        anchors.fill: parent
        visible: icon.known
        source: icon.known ? Icons.url(icon.name, icon.color) : ""
        sourceSize.width: Math.ceil(icon.size * Screen.devicePixelRatio)
        sourceSize.height: Math.ceil(icon.size * Screen.devicePixelRatio)
        smooth: true
    }
}
