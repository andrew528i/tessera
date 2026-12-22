import QtQuick
import QtQuick.Shapes
import "Icons.js" as Icons

Item {
    id: icon
    property string name: ""
    property color color: "black"
    property real size: 16
    readonly property bool known: Icons.paths[name] !== undefined

    implicitWidth: size
    implicitHeight: size
    layer.enabled: true
    Accessible.ignored: true

    Shape {
        width: 16
        height: 16
        scale: icon.size / 16
        transformOrigin: Item.TopLeft
        antialiasing: true
        visible: icon.known

        ShapePath {
            strokeColor: icon.color
            strokeWidth: 1.5
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.known ? Icons.paths[icon.name] : "" }
        }
    }
}
