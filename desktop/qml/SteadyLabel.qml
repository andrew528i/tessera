import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Label {
    id: steady
    property string wanted: ""
    property bool live: true
    property int lines: 0
    property string kept: ""
    function keep() {
        if (wanted.length > kept.length) {
            kept = wanted
        }
    }
    onWantedChanged: Qt.callLater(keep)
    onLiveChanged: kept = wanted
    visible: wanted.length > 0 || kept.length > 0 || lines > 0
    text: wanted
    Accessible.ignored: wanted.length === 0
    Layout.fillWidth: true
    Layout.preferredHeight: Math.max(implicitHeight, longest.implicitHeight, lines * Math.ceil(metrics.height))
    wrapMode: Text.WordWrap

    FontMetrics { id: metrics; font: steady.font }
    Text {
        id: longest
        visible: false
        width: steady.width
        text: steady.kept
        font: steady.font
        wrapMode: Text.WordWrap
    }
}
