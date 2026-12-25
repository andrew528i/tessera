import QtQuick
import QtQuick.Window
import "Icons.js" as Icons

Item {
    id: icon
    property string name: ""
    property color color: "black"
    property real size: 16
    readonly property bool known: Icons.paths[name] !== undefined
    readonly property string stroke: "rgb(" + Math.round(color.r * 255) + "," + Math.round(color.g * 255) + "," + Math.round(color.b * 255) + ")"

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    Image {
        objectName: "iconImage"
        anchors.fill: parent
        visible: icon.known
        smooth: true
        sourceSize: Qt.size(Math.ceil(icon.size * Screen.devicePixelRatio), Math.ceil(icon.size * Screen.devicePixelRatio))
        source: icon.known ? "data:image/svg+xml;utf8," + encodeURIComponent("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\" width=\"16\" height=\"16\"><path d=\"" + Icons.paths[icon.name] + "\" fill=\"none\" stroke=\"" + icon.stroke + "\" stroke-opacity=\"" + icon.color.a + "\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>") : ""
    }
}
