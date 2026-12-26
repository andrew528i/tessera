import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Label {
    id: steady
    property string wanted: ""
    property bool live: true
    property int lines: 0
    property string sample: ""
    property string roomFor: ""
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
    Layout.preferredHeight: Math.max(implicitHeight, longest.implicitHeight, roomFor.length > 0 ? room.implicitHeight : 0, lines * Math.ceil(line.implicitHeight))
    wrapMode: Text.WordWrap

    Text {
        id: line
        visible: false
        text: steady.sample || "X"
        font: steady.font
    }
    Text {
        id: room
        visible: false
        width: steady.width
        text: steady.roomFor
        font: steady.font
        wrapMode: Text.WordWrap
    }
    Text {
        id: longest
        visible: false
        width: steady.width
        text: steady.kept
        font: steady.font
        wrapMode: Text.WordWrap
    }
}
