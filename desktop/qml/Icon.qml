import QtQuick
import QtQuick.Shapes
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
    layer.enabled: GraphicsInfo.api === GraphicsInfo.Software
    layer.textureSize: Qt.size(Math.ceil(size * Screen.devicePixelRatio), Math.ceil(size * Screen.devicePixelRatio))
    layer.smooth: true
    Accessible.ignored: true

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        antialiasing: true
        visible: icon.known

        ShapePath {
            scale: Qt.size(icon.size / 16, icon.size / 16)
            strokeColor: icon.color
            strokeWidth: 1.5 * icon.size / 16
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.known ? Icons.paths[icon.name] : "" }
        }
    }
}
