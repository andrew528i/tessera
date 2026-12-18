import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: icon
    property string title: ""
    property string source: ""
    property int size: 30
    property bool logo: false
    readonly property bool hasImage: image.status === Image.Ready
    width: size
    height: size
    radius: Math.round(size * 0.28)
    clip: true
    color: hasImage ? palette.base : palette.tile(title)

    TesseraPalette { id: palette }

    Image {
        id: image
        objectName: "entryIconImage"
        anchors.centerIn: parent
        width: icon.logo ? Math.round(icon.size * 0.625) : icon.size
        height: width
        source: icon.source
        sourceSize.width: width * 2
        sourceSize.height: height * 2
        fillMode: Image.PreserveAspectFit
        smooth: true
        mipmap: true
        asynchronous: true
        visible: icon.hasImage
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
