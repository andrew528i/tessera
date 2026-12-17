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
    clip: true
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
