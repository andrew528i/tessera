import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Shapes
import QtQuick.Window

Item {
    id: badge
    objectName: "totpCountdown"
    property int period: 30
    property int remaining: 0
    property real size: 30
    readonly property real fraction: period > 0 ? Math.max(0, Math.min(1, remaining / period)) : 0
    readonly property color tint: remaining <= 5 ? theme.danger : remaining <= 10 ? theme.warning : theme.highlight
    property real shownFraction: fraction

    implicitWidth: size
    implicitHeight: size
    layer.enabled: GraphicsInfo.api === GraphicsInfo.Software
    layer.textureSize: Qt.size(Math.ceil(size * Screen.devicePixelRatio), Math.ceil(size * Screen.devicePixelRatio))
    layer.smooth: true
    Accessible.role: Accessible.StaticText
    Accessible.name: qsTr("%n second(s) left", "", remaining)

    Behavior on shownFraction {
        enabled: !theme.reducedMotion
        NumberAnimation { duration: theme.motionEmphasis }
    }

    TesseraPalette { id: theme }

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        antialiasing: true

        ShapePath {
            strokeColor: theme.mid
            strokeWidth: 3
            fillColor: "transparent"
            PathAngleArc {
                centerX: badge.width / 2
                centerY: badge.height / 2
                radiusX: badge.width / 2 - 1.5
                radiusY: badge.height / 2 - 1.5
                startAngle: 0
                sweepAngle: 360
            }
        }
        ShapePath {
            strokeColor: badge.tint
            strokeWidth: 3
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathAngleArc {
                centerX: badge.width / 2
                centerY: badge.height / 2
                radiusX: badge.width / 2 - 1.5
                radiusY: badge.height / 2 - 1.5
                startAngle: -90
                sweepAngle: 360 * badge.shownFraction
            }
        }
    }

    Label {
        objectName: "totpSeconds"
        anchors.centerIn: parent
        text: badge.remaining
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
        Accessible.ignored: true
    }
}
