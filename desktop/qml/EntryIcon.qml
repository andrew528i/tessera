import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: icon
    property string title: ""
    property string source: ""
    property int size: 30
    readonly property bool hasImage: image.status === Image.Ready
    width: size
    height: size
    radius: Math.round(size * 0.28)
    color: hasImage ? "transparent" : palette.tile(title)

    TesseraPalette { id: palette }

    Image {
        id: image
        objectName: "entryIconImage"
        anchors.fill: parent
        source: icon.source
        sourceSize.width: icon.size * 2
        sourceSize.height: icon.size * 2
        fillMode: Image.PreserveAspectFit
        smooth: true
        mipmap: true
        asynchronous: true
        visible: icon.hasImage
    }

    ShaderEffectSource {
        id: imageSource
        sourceItem: image
        hideSource: true
        live: true
        visible: icon.hasImage
        width: icon.size
        height: icon.size
    }

    ShaderEffect {
        anchors.fill: parent
        visible: icon.hasImage
        property variant source: imageSource
        property real corner: icon.radius / icon.size
        fragmentShader: "uniform sampler2D source; uniform lowp float qt_Opacity; uniform highp float corner; varying highp vec2 qt_TexCoord0; void main() { highp vec2 q = abs(qt_TexCoord0 - vec2(0.5)) - vec2(0.5 - corner); highp float dist = length(max(q, vec2(0.0))) - corner; highp float alpha = 1.0 - smoothstep(-0.02, 0.02, dist); gl_FragColor = texture2D(source, qt_TexCoord0) * qt_Opacity * alpha; }"
    }

    Rectangle {
        anchors.fill: parent
        visible: icon.hasImage
        radius: icon.radius
        color: "transparent"
        border.width: 1
        border.color: palette.mid
    }

    Label {
        objectName: "entryIconLetter"
        anchors.centerIn: parent
        visible: !icon.hasImage
        text: (icon.title.trim().charAt(0) || "?").toUpperCase()
        color: palette.windowText
        font.pixelSize: Math.round(icon.size * 0.42)
        font.weight: Font.DemiBold
    }
}
