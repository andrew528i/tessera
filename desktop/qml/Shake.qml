import QtQuick

Translate {
    id: shift
    readonly property TesseraPalette theme: TesseraPalette {}
    readonly property SequentialAnimation motion: SequentialAnimation {
        NumberAnimation { target: shift; property: "x"; to: -6; duration: 40; easing.type: Easing.OutQuad }
        NumberAnimation { target: shift; property: "x"; to: 6; duration: 80; easing.type: Easing.InOutQuad }
        NumberAnimation { target: shift; property: "x"; to: -4; duration: 70; easing.type: Easing.InOutQuad }
        NumberAnimation { target: shift; property: "x"; to: 3; duration: 60; easing.type: Easing.InOutQuad }
        NumberAnimation { target: shift; property: "x"; to: 0; duration: 50; easing.type: Easing.OutQuad }
    }

    function start() {
        if (theme.reducedMotion) {
            return
        }
        motion.stop()
        x = 0
        motion.start()
    }
}
